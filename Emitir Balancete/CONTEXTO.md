# Emitir balancete

## Objetivo
Tira o balancete no Domínio e salva em PDF, sem cadastro: a empresa é digitada na hora (como no F8). Só existe em Rust (`nativo/crates/automacoes/src/emitir_balancete/`); abre pelo item **Emitir balancete** do painel lateral da Central nativa (seção "Domínio"), numa aba sem empresa. Não está no catálogo.

## Fluxo (receita de fábrica, `receita.json` desta pasta)
1. **F8** → espera 1 s → digita a empresa (área de transferência, aceita acento) → **Enter** → **3 s** (exatos).
2. **Alt+R**, **B** → espera a tela de parâmetros.
3. Digita a competência (só dígitos, `MMAAAA`) → **Alt+O**.
4. Espera o balancete abrir (procura o ícone PDF por imagem); sem dados, avisa e passa para a próxima.
5. Clica no ícone PDF, espera a janela de salvar, cola **`balancete Empresa MM-AAAA`** (Alt+N, Ctrl+A), Alt+S e confere que a janela fechou. O Domínio salva na pasta do último salvamento.
6. 6 s, Esc, 3 s, Esc, 3 s. Várias empresas: uma por linha; depois de um erro, Esc 2x antes da próxima.

As ações, as variáveis (`{empresa}`, `{competencia}`, `{competencia_digitos}`, `{data_inicial}`, `{data_final}`, `{arquivo_nome}`) e o `FATOR_ESPERA` (1,6, menos nas esperas `"exato"` e nas de 30 s ou mais) são os dos Relatórios da Folha (`Folha/CONTEXTO.md`). A receita pode ser editada na tela ("Salvar receita"; "Receita de fábrica" volta à original).

## Posição do ícone PDF
Usa o `calibracao.json` e `alvos/icone_pdf.png` **desta pasta**; enquanto não houver, usa os da pasta `Folha/` (a pré-visualização do Domínio é a mesma). "Calibrar cliques" grava aqui, com um balancete aberto. `receita.json`, `calibracao.json` e `alvos/` são de cada computador (fora do git).

## Testes
`cargo test -p automacoes --lib emitir_balancete` (dentro de `nativo/`): passos da receita na ordem do pedido, nome do arquivo, sem dados, erro com Esc 2x, Parar e a calibração da Folha como alternativa. O robô só é testado com o Domínio aberto: primeiro com "Simular" marcado, depois uma empresa.
