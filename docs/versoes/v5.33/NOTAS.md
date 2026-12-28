# v5.33: cadastro e Configurações (design novo, etapa 12)

**Data:** 28/12/2026 · **PR:** este

## O que mudou
**Configurações** passa a ser uma tela da Central (menu, busca ou Ctrl+vírgula). Antes, o item abria o `central.json`.
- Tema: Claro, Escuro ou Seguir o Windows, com uma amostra de cada um.
- Dados: conferir o cadastro, recarregar, abrir a pasta dos dados e abrir o `central.json`.
- A lista dos atalhos de teclado e a versão.

**Cadastro da empresa:**
- Cada lançamento diz se o histórico é da **regra geral** ou **desta empresa**, com "Voltar à geral" para desfazer.
- O rodapé conta as alterações não salvas. Fechar com alteração pergunta antes: Salvar, Descartar ou Continuar editando.
- Ctrl+S salva. CNPJ com dígitos a menos ou a mais aparece embaixo do campo (é só um aviso, não impede salvar).
- A janela usa a altura da tela e mostra mais lançamentos.

**O formato do cadastro não mudou:** o que é gravado é o mesmo de antes.

**Versão** da Central nativa: 5.33.0.

## Testes
- `conta_o_que_mudou`, `abrir_a_ficha_nao_e_mudanca`, `regra_geral_ou_desta_empresa`, `cnpj`.
- Telas conferidas no Linux com empresas fictícias, nos dois temas e em janela pequena. Conferido também que nada é gravado antes de salvar.

## Pendente
- Conferir no Windows.
- Ficou de fora: mudar a pasta dos dados pela tela (mexe em onde os dados ficam) e a cópia de segurança (função nova).
