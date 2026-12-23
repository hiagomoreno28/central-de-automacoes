# Automação de relatórios de Folha no Sistema Domínio

## Objetivo
Parte da Central nativa (Rust) que simula o que um contador faz no **Domínio Folha**: troca de empresa, abre relatório por atalhos, preenche competência/datas, salva em PDF.

## Interface
- Empresas: lista salva em `empresas.json` (adicionar uma/várias, remover, marcar quais rodam). O nome é usado no F8 e no nome do PDF.
- Competência MM/AAAA, relatórios (lista), botão Simular, Iniciar, Parar, "Calibrar cliques", "Testar posição (sem clicar)".

## Fluxo de cada relatório (receita)
1. **F8** → espera → digita nome da empresa → Enter → espera. Roda **uma vez por empresa** (antes do 1º relatório; refeito após um erro), fora das receitas (`ABRIR` no script).
2. Menu: **Alt+R**, **F** (Folha), depois letra: Resumo = `r`, Relação de Férias = `f`, Relação de Rescisões = `s`, Relação da Folha = `a`.
3. Tela de parâmetros:
   - **Resumo Mensal**: Tab (vai à competência) → competência (só dígitos, ex. 092026) → Tab → competência "até" → Tab → `f` (Folha Mensal) → Enter → Alt+O.
   - **Férias / Rescisões**: campo já selecionado → data inicial (01MMAAAA) → Tab → data final (último dia do mês) → Alt+O.
   - **Relação da Folha**: competência → Tab → competência → Alt+O.
4. Depois do Alt+O: `verificar_relatorio` procura o ícone PDF por imagem **o tempo todo, por até 35 s**, e segue assim que ele aparece. Se não abrir = aviso "sem dados": Enter + Esc e pula o relatório (print salvo em `alvos/ultima_falha.png`). A captura cobre todos os monitores (Domínio fica no 2º monitor) e a imagem é aberta pelo Pillow (OpenCV não lê caminhos com acento).
5. **Salvar PDF**: clica no ícone PDF (posição FIXA em `calibracao.json`; guarda a janela ativa antes do clique), `esperar_janela_salvar` (até 15 s espera uma janela NOVA em primeiro plano; se não reconhecer, avisa e segue), `nome_arquivo` (Alt+N, Ctrl+A, cola `{empresa} - {relatório} MM-AAAA` só se a janela de salvar ainda estiver ativa), **Alt+S**, `conferir_salvou` (a janela precisa fechar em 10 s). A janela de salvar do Domínio é própria (labels em inglês: File name/Save), não a do Windows. Área de transferência via API do Windows (a do tkinter não é segura fora da thread principal). O Domínio lembra a última pasta.
6. Após salvar: espera **6 s**, Esc, 3 s, Esc, 3 s (tempos exatos, `"exato": true`).
7. Ao trocar de empresa (a partir da 2ª): Esc 2x, espera 1,5 s, depois F8.

## Decisões / ajustes
- `FATOR_ESPERA = 1.6`: todas as esperas +60% (notebook lento), exceto as de 30 s ou mais e as marcadas `"exato"`.
- Ações de receita: `atalho`, `tecla` (com `vezes`), `escrever` (tecla a tecla, bom para máscara), `digitar` (clipboard), `esperar`, `clicar_alvo`, `verificar_relatorio`, `clicar_imagem`, `comentario`.
- Variáveis: `{empresa}`, `{competencia}`, `{competencia_digitos}`, `{data_inicial}`, `{data_final}`, `{arquivo}`, `{arquivo_nome}`.
- Consciência de DPI ativada (SetProcessDpiAwareness) para evitar cliques deslocados.

- Registro mostra o tempo de cada relatório e o total.
