# Estilo visual da Central e das automações

Guia do visual aprovado em 23/10/2026 (v2.10). Ele segue o design system "Central de Automações" que o escritório mandou: interface fosca, monocromática e calma. Cinzas em camadas fazem quase todo o trabalho; o único elemento de alto contraste é o trilho escuro de navegação, e a única cor é o verde de tendência positiva. Substitui o visual da v2.1 (faixa escura com grade, letra pixel, verde-limão e creme).

Tudo está em `nativo/crates/visual` (e as peças das telas das automações em `automacoes::comum::tela`): uma mudança de cor ou fonte feita ali vale para a Central e todas as automações no próximo `gerar_nativo.ps1`. O visual só muda a aparência: nenhum comportamento depende dele. As seções sobre o `visual.py`, o `central_automacoes.py` e o Tk (Peças, Peças da Central, Como usar numa automação nova, Limites do Tk) descrevem a versão Python, que saiu em 06/12/2026: ficam como histórico.

## Central nativa: grafite e jade (23/12/2026, vale hoje)

Design aprovado pelo escritório em 23/12/2026. As cores ficam em `nativo/crates/visual/src/tema.rs`, nos temas **claro** e **escuro**; as telas pedem `visual::tema()` e usam pelo papel (`tema().tinta`, `tema().ambar_fundo`). As constantes das seções seguintes (`TINTA`, `TRILHO`, `ACENTO`...) saíram: as cores citadas nelas são histórico, o layout e as peças continuam valendo.

- **Tema:** segue o Windows. O item "Tema" no pé do menu troca entre "do Windows", "claro" e "escuro", e a escolha fica gravada.
- **Nenhuma cor fixa numa tela.** Cor nova entra em `Tema`, nos dois temas, com o par no teste de contraste (`textos_legiveis_nos_dois_temas`: 4,5:1 nos textos, 3:1 no contorno dos campos).
- **Cor tem significado:** jade (`acento`, `primaria`, `verde`) é marca, botão principal, progresso e feito; vermelho é erro ou atraso; âmbar é espera; azul (`info`) é informação neutra. O resto é grafite.
- **Teclado:** Ctrl+número vai às telas do menu. Tecla sozinha (Esc, setas) se pergunta com `visual::tecla`, que só responde quando não há campo em uso, lista aberta nem janela por cima; o atalho aparece na dica (`visual::dica`). Esc fecha uma camada por vez.
- **Simular e gerar:** a tela é a de `comum/simulacao.rs` (passos, situação, avisos, lançamentos, valores, arquivos, registro e histórico). A automação só entrega o que o `apurar` devolveu em `Resultado`; um botão principal por vez, e "Gerar TXT" só depois de uma simulação sem erro.
- **Departamentos não têm cor própria** (pedido do escritório): `cor_depto` devolve a mesma para todos e o nome diz qual é.
- **Situação tem ícone e texto**, nunca só a cor (`a_fazer`, `andamento`, relógio, `alerta`, `check`).
- **Menu lateral** no mesmo fundo da janela, separado por uma linha, com o item atual em `marcado` e o ícone em jade.
- **Algarismos da Geist com a mesma largura** (os tabulares da própria fonte viraram o padrão nos `.ttf` de `fontes/`), para os valores alinharem nas colunas.
- **Muitas opções ficam numa lista na vertical** com busca, filtro "Falta resolver" e a situação de cada uma, e o detalhe da escolhida ao lado (`importacao_extrato/tela/bancos.rs`). Nunca lado a lado, que passa da borda. Abaixo de 760 px livres, a lista fica em cima do detalhe.
- **Registro de frases** quebra a linha (`registro_quebrado`); o que mostra linhas de TXT rola para o lado (`registro`).
- **Aviso com Desfazer** (`central/src/brinde.rs`): aparece embaixo por 8 segundos depois de mudar uma tarefa; o mouse em cima segura. Se a tarefa mudou de novo nesse meio tempo, não desfaz e avisa.

## Central nativa: redesenho de 04/12/2026

A Central nativa (`nativo/crates/visual`) passou para o visual do canvas "Versão livre", aprovado pelo escritório em 04/12/2026. As constantes continuam com os nomes das tabelas abaixo, mas com os valores novos.

- Fundo creme `PRINCIPAL #F3F2EE`, cartões brancos (`ELEVADO`, raio 18, sombra leve), `PAINEL #ECEAE3` para colunas e faixas, linhas `#E3E1DA`, tinta `#16171B`, texto apagado `#5B5D66`.
- Menu lateral escuro (`TRILHO #16171B`, 232 px), item atual em `TRILHO_ATIVO #2A2C33` com a barrinha `ACENTO #D4F25A` (lima); grupos Trabalho, Análise e Ferramentas em caixa alta pequena; no pé, Configurações, o andamento da competência (barra lima) e o usuário (círculo `AZUL`).
- Situações: a fazer cinza, em andamento `AZUL #3B5BFD`, aguardando `AMBAR #E0A100`, com erro `VERMELHO #D64535`, feita `VERDE #1F9D63`, cada uma com fundo claro e tinta escura (`*_FUNDO`, `*_TINTA`).
- Departamentos (`cor_depto`): Folha verde-azulado `#0F766E`, Balancete índigo `#4338CA`, Fiscal laranja `#C2620A`, Impostos rosa `#BE185D`, sempre com o selo claro do mesmo tom.
- Um botão escuro por tela continua valendo; os selos são raio 6, chips de filtro são cápsulas (raio 15).
- **Tela do Mês** (23/12/2026, no lugar do anel e dos cartões com selo de departamento): quatro indicadores (rótulo em `legenda`, número em 26, vermelho só fora do normal), faixas dos prazos de 16 px com meta em losango vazado e o limite como traço, e duas visões em cápsula, Quadro e Grade. Cartão do quadro: nome, empresa, prazo ou motivo e o ícone da situação; checklist mostra os três próximos passos. Na Grade, o feito fica em `sutil`; só erro e espera têm fundo.
- **Tela de Empresas** (23/12/2026, no lugar dos cartões em páginas): lista em um cartão só (nome, frase em `legenda`, barra e feitas/total), que encolhe para 280 px quando uma empresa abre ao lado. No checklist, linha de 44 px com o ícone da situação, a feita em `apagado` e sem contorno no botão. Abaixo de 760 px a empresa ocupa o lugar da lista.
- **Configurações e janelas de edição** (28/12/2026): uma linha por ajuste, com nome, explicação em `legenda` e o botão à direita. Janela que edita conta as alterações não salvas no rodapé (`ambar_tinta`) e, ao fechar, pergunta "Salvar, Descartar ou Continuar editando", com Esc no último. O que é herdado aparece em `apagado` ("Regra geral") e o que é próprio em `tinta`, com o link jade para voltar.
- **Gargalos** (23/12/2026): mapa com uma cor só, o jade misturado ao `elevado` de 8% (cedo) a 52% (tarde), com o número em `tinta`. Mês sem fechar fica com contorno e "faltam N". O que não é o mapa nem a previsão fica atrás de "Mostrar detalhes".
- **Linha do tempo** (28/12/2026, em Prazos): duas faixas de 13 px por departamento, trabalho cheio em `verde` e espera ou erro riscada em `ambar`, para se distinguir sem a cor. Meta em losango vazado, limite em traço (vermelho só se venceu com tarefa aberta), previsão em círculo.
- **Situação vista pela Central** (05/12/2026): quando a situação vem dos arquivos (TXT na pasta, revisão, PDF na pasta do mês), o painel da tarefa diz de onde veio em `legenda` `SUTIL` logo abaixo das situações: "Pela Central: TXT gerado em 03/12 14:20: ….txt." Com marcação feita à mão, a frase vira "A Central viu: …. Vale a situação marcada." No cartão do quadro, Aguardando e Com erro sem motivo digitado mostram o que a Central viu na linha da empresa, na tinta da situação; na tela da empresa, "Em aberto neste mês" mostra o mesmo no lugar do prazo. Não há selo nem ícone próprio para "automática": a situação é a mesma, só a frase muda.
- **Navegação numa janela só** (05/12/2026, pedido do escritório: "é como se eu abrisse uma janela dentro da central"): a automação aberta é mais uma tela da Central, não uma janela por cima. O menu lateral **não sai** com uma automação na frente (quem quiser espaço fecha pelo botão do topo, 52 px). Não há faixa de abas nem aba "Central" com a casinha: as automações abertas ficam no grupo **Abertas** do menu, logo acima do pé (ícone `arquivo`, nome em `corpo`, " · Empresa curta" em `legenda` `TRILHO_SUTIL`, cortado numa linha; a da frente marcada como os outros itens, com `TRILHO_ATIVO` e a barrinha lima, e o "×" nela sempre e nas outras só no hover). Muitas abertas: o grupo rola no espaço até o pé, e a que vem para a frente aparece sozinha. Menu fechado: só o ícone, com o nome no hover. Em cima da automação, o **caminho** em `legenda`: "Empresas › Cd Produtos › Relatórios da Folha" (as partes de antes em `APAGADO`, clicáveis, escurecendo no hover; a atual em `legenda_m` `TINTA`; "Ferramentas › Emitir balancete" para a sem cadastro) e "× Fechar" à direita; embaixo dele, a faixa da tarefa do mês. Clicar em Mês, Empresas ou Análise mostra a tela e deixa a automação aberta, do jeito que estava; fechar a da frente volta para a tela da Central em que se estava.
- Grade mês a mês (tela da empresa): casas de raio 7; feita em `VERDE` cheio com o ✓ (ícone `check`, a Geist não tem o caractere), as outras situações no fundo claro delas e a fazer em `PAINEL`. Caracteres fora da Geist (✓, ◆, …) aparecem como quadradinho: desenhar com `icone` ou trocar por texto.

### Telas das automações na Central nativa (05/12/2026)

As telas das automações em Rust (`nativo/crates/automacoes/src/*/tela.rs`) passaram para o mesmo visual das telas principais (pedido do escritório: "abro uma tela de automação e é completamente arcaica"). Até aqui elas já usavam as cores e a Geist, mas no layout antigo: tudo solto no fundo creme, abas feitas de botões, campos de 28 px e cores de aviso próprias de cada tela. As peças ficam em `automacoes::comum::tela` (as genéricas em `crates/visual`, que as telas principais também usam):

- **Ordem da tela**, de cima para baixo: `cabecalho` (título em `titulo`, subtítulo em legenda com a empresa e o que a identifica, ações à direita com um principal só) → cartão de **entrada** (`entrada`: campos com o rótulo em cima, `campo_rotulado`, separados por `divisor`) → **abas em cápsula** (`abas`, os chips dos filtros do Mês) com o resumo à direita → o conteúdo (tabela, registro, histórico) em cartões.
- **Botões** em caixa de frase: "Conferir", "Revisar", "Comparar" (antes "CONFERIR"...). O principal fica no cabeçalho, não perdido numa fileira de botões.
- **Ações que não cabem ao lado do título** (v5.30): o `cabecalho` as desce para a linha de baixo sozinho; a tela não precisa tratar.
- **Totais que filtram** (Fechar o mês em lote, v5.30): cartões com o número e a situação; o clicado fica em `painel` com a borda `apagado`, e o zero fica apagado.
- **Dois lados numa tabela só** (Conciliar lançamentos, v5.30): abre só com as diferenças; o par fica apagado na mesma linha, e o que sobrou, em `tinta`, só no lado dele.
- **Campos e combos com 36 px** (`campo`, `combo`), a altura do `Botao`, para alinharem na mesma linha.
- **Arquivos de entrada**: `linha_arquivo` (rótulo, selo "encontrado"/"1 PDF" em verde ou o que falta no tom certo, o nome e os botões à direita).
- **Selos e cores de situação**: `Tom` (`Ok`, `Atencao`, `Erro`, `Info`, `Neutro`) dá o par fundo claro / tinta escura do Mês (`selo_tom`); o texto das linhas de tabela usa `COR_OK`, `COR_ATENCAO`, `COR_ERRO`, `COR_INFO` (as tintas do verde, âmbar, vermelho e azul). Nada de `Color32::from_rgb` solto numa tela.
- **Tabela** (`tabela`): cartão branco de raio 14 com sombra curta, cabeçalho numa faixa `PAINEL` com os títulos alinhados como as colunas, linha sob o mouse em `SOBRE` e a marcada em `AZUL_FUNDO` (antes, sublinhada).
- **Registro e histórico**: dentro de `secao("Registro")` e de `historico(...)` (cartão "Histórico" com a nota ao lado do título); a tela de `comum::simulacao` põe as duas colunas lado a lado quando a aba tem 900 px ou mais. Com o menu lateral sempre do lado, a grade do histórico rola também para o lado dentro do cartão em vez de passar da borda.
- **Telas com robô** (Relatórios da Folha, Emitir balancete): `topo_robo` (Iniciar, Parar, Calibrar cliques, Testar posições e o selo "Rodando"), `duas_colunas` com a configuração em cartões à esquerda e, à direita, a receita (`editor_texto`) e o registro.
- **Simular e gerar** (Estoque, RJ, EFDs): `Simulacao::topo` e `Simulacao::corpo` (`comum::simulacao`), `escolha_empresa` (combo só com mais de uma empresa; com uma, o nome está no subtítulo) e `sub_empresas`.
- **Lendo em segundo plano** (05/12/2026): enquanto a automação lê (PDFs do mês, extrato, razão), o cabeçalho mostra à esquerda das ações o `selo_lendo` (selo azul `Tom::Info` com o que está lendo, "Lendo os PDFs do mês...", e a rodinha em `COR_INFO`); os botões do cabeçalho ficam apagados (`.ativo(false)`) e o cartão de entrada desligado, sem cortina nem janela por cima: o resto da tela (registro, histórico, outras abas) continua respondendo.
- Tela com duas formas de trabalhar (Conciliação Bancária, 05/12/2026): "Todas as contas" e "Uma conta" como `abas` logo abaixo do cabeçalho, nas duas; cada aba tem o seu principal no cabeçalho ("Conciliar todas" / "Comparar"). A tabela das contas pinta a linha pela situação (batendo `COR_OK`, divergência nova `COR_ERRO` em negrito, incompleta ou diferença de antes `COR_ATENCAO`), o resumo vai em selos à direita das abas e a linha marcada ganha no cabeçalho a ação que abre o detalhe ("Ver dias da conta", também no duplo clique).
- Tabelas de apontamentos (Conciliação de Fornecedores, 05/12/2026): o nível pinta a linha, ERRO em `COR_ERRO` (em negrito), ATENÇÃO em `COR_ATENCAO`, INFO em `COR_INFO`; lançamento já casado em `APAGADO`. O resumo vai em selos (`selo_tom`) à direita das abas, e a linha marcada abre embaixo a sugestão e os lançamentos do fornecedor.

## Cores

Monte cada tela como camadas, de trás para frente: `CANVAS` → `PRINCIPAL` → `PAINEL` → `ELEVADO`. Campos ficam um degrau abaixo, em `AFUNDADO`.

| Nome no código | Token do design | Cor | Onde usar |
|---|---|---|---|
| `CANVAS` | canvas | `#C2C2C2` | Fundo da janela da Central, atrás do painel |
| `PRINCIPAL` | surface-main | `#CBCBCB` | Área de conteúdo; fundo das automações |
| `PAINEL` | surface-panel | `#D5D5D5` | Painel lateral, faixa de abas, cápsula do trilho, cabeçalho das tabelas |
| `ELEVADO` | surface-raised | `#E6E6E6` | Cartões, item ativo da navegação, aba atual, tabelas e textos longos |
| `AFUNDADO` | surface-sunken | `#C4C4C4` | Campos de texto, busca, combos |
| `SOBRE` | surface-hover | `#DDDDDD` | Hover de botões e itens |
| `TRILHO` / `TRILHO_ATIVO` / `TRILHO_TINTA` | rail, rail-active, rail-ink | `#2B2B2B` / `#4A4A4A` / `#F2F2F2` | Trilho de ícones, botão principal, marca da empresa, avatar |
| `TINTA` | ink | `#262626` | Texto principal e ícones de navegação; anel de foco |
| `APAGADO` | ink-muted | `#505050` | Rótulos de seção, subtítulos, descrições, abas inativas, contagens |
| `SUTIL` | ink-subtle | `#6B6B6B` | Só ícones secundários (lupa, seta do cartão, `×` da aba). Não usar em texto |
| `INATIVO` | — | `#8E8E8E` | Itens do design que ainda não têm função (Painel, Biblioteca, Novos...) |
| `LINHA` / `LINHA_CAMPO` | line, line-control | `#B7B7B7` / `#AAAAAA` | Divisores; borda de campos e botões secundários |
| `CONTAGEM` | count-bg | `#C9C9C9` | Pílulas de contagem, selo "Aberta", seleção em listas e tabelas |
| `POSITIVO` / `POSITIVO_FUNDO` | positive | `#186A42` / `#CFE9DA` | Só tendência positiva, sempre com seta ↑ e sinal; também o "Tudo certo" |
| `ERRO` | — | `#B3261E` | Avisos de erro |

Regras:
- As cores com transparência do design (hover, linhas, brilho) viraram cores sólidas já misturadas com o fundo, porque o Tk não tem transparência.
- Um único botão escuro (principal) por tela. O resto em contorno.
- Cores de situação nas tabelas (vermelho, âmbar, azul, verde) continuam as de cada automação; elas não são cores do tema.

## Fontes

Geist para tudo, em 400 e 500 (nada de negrito); Geist Mono só no rótulo vertical do trilho. Tamanhos em pixels.

| Nome em `fonte(...)` | Token | Fonte | Onde |
|---|---|---|---|
| `titulo` | page-title | Geist 28 | Título da página ("Empresas", nome da empresa) |
| `secao` | section-title | Geist 24 | Cabeçalho das automações |
| `nav` | nav | Geist Medium 15 | Itens do painel, nome nos cartões, usuário |
| `corpo` / `corpo_m` | body | Geist 14 / Medium 14 | Texto, campos, descrições / botões |
| `legenda` / `legenda_m` | caption | Geist 13 / Medium 13 | Subtítulos, rótulos de seção / nome da área, abas |
| `contagem` | count | Geist Medium 11 | Pílulas de contagem |
| `trilho` | rail-label | Geist Mono Medium 9 | Rótulo vertical do trilho (caixa alta espaçada) |
| `texto` | — | Consolas 12 | Textos longos (validação do cadastro) |

- `fontes/` tem Geist Regular, Geist Medium e Geist Mono Medium (estáticas, do Google Fonts) com a licença OFL. Elas são carregadas só para o processo (`AddFontResourceExW`, privado), então não precisa instalar nada no Windows. O `gerar_central.ps1` as coloca dentro do programa (`--add-data`).
- No Windows o peso 500 aparece como a família "Geist Medium". Se as fontes não carregarem, o visual usa Segoe UI e Segoe UI Semibold.
- Texto em português do Brasil e em caixa de frase ("Nova empresa", "Pasta da empresa"), nunca Title Case nem caixa alta (só o rótulo do trilho).

## Espaço e forma

- Grade de 4 px: 12 dentro de itens, 16 em cartões, 24 entre blocos, 32 na área de conteúdo.
- Raios crescem com o objeto: 6 (chips, `×` da aba), 10 (itens, campos, botões), 14 (cartões, trilho), 20 (painel e cápsula do trilho).
- "Vidro" do design: superfície `ELEVADO`, brilho de 1 px no topo e sombra curta. O Tk não tem sombra: a sombra é um contorno `SOMBRA` deslocado 2 px para baixo (`Bloco(..., elevado=True)`).

## Peças (`visual.py`, versão Python: histórico)

- **Botao**: retângulo arredondado de 36 px. `"contorno"` (comum), `"primario"` (escuro, um por tela) e `"fantasma"` (sem borda). `icone="seta"` põe a seta ↗ depois do texto. Aceita `configure(text=..., state=...)` e funciona com Tab, Enter e espaço.
- **Bloco**: área de cantos arredondados com o conteúdo em `.dentro`. `elevado=True` para cartões; `borda=` e `mudar_cor(...)` para campo com foco e hover de cartão.
- **Pilula**: contagem (`CountBadge`) ou selo com ponto ("Aberta").
- **icone(canvas, nome, x, y, tamanho, cor)**: ícones de linha no estilo Lucide, desenhados no Canvas (sem arquivo de imagem). Nomes em `ICONES`.
- **Faixa**: cabeçalho das automações (nome em `secao`; à direita a empresa do `--empresa` com as iniciais num quadrado escuro).
- **Botão liga/desliga**: `ttk.Checkbutton(..., style="Chip.Toolbutton")`, contorno quando desligado e escuro (`TRILHO`) quando ligado (automações na tela de cadastro).
- **Tema dos widgets** (`estilizar`): tema `clam` do ttk com a paleta, para botões, campos, combos, marcações, tabelas (cabeçalho em `PAINEL`), abas, molduras e barras de rolagem. Os `Text` e `Listbox` do tk seguem as cores pelo banco de opções (só os criados depois de `aplicar`).

## Peças da Central (`central_automacoes.py`, versão Python: histórico)

- **Sem trilho de ícones**: o trilho escuro do design (NavRail) e os pontos da janela saíram a pedido do escritório (23/10/2026). A engrenagem virou o item "Configurações" no pé do painel lateral (abre o `central.json`).
- **Sem margem em volta**: o painel lateral e a faixa em `PAINEL` vão até a borda da janela; só a área principal (`PRINCIPAL`, raio 16) fica recuada 8 px (pedido do escritório, 23/10/2026).
- **Páginas em vez de rolagem**: a tela da Central não rola. Os cartões que não cabem na altura vão para as páginas seguintes, com os números (1, 2, 3...) e as setas ‹ › no rodapé da área principal; a página atual em `primario`. A roda do mouse troca de página. Peça `Paginas` em `central_automacoes.py`: mede a altura de cada linha de cartões na largura atual e refaz as páginas quando a janela muda de tamanho; o nome da área se repete na página em que ela continua. **Áreas lado a lado** (flex-wrap, escolha do escritório, 23/10/2026): área com menos cartões que colunas ocupa só as colunas dela e a próxima vem ao lado, se couber (ex.: Fiscal, Contábil e Folha na mesma linha); senão quebra a linha. Área com mais cartões que colunas fica sozinha. Tudo se refaz quando a largura muda (`Paginas.faixas`).
- **Painel lateral** (272 px): usuário (nome e e-mail de `"usuario"` no `central.json`, senão o usuário do Windows e a versão), grupos "Projetos" (Painel, Empresas, Biblioteca, Projetos compartilhados) e "Status" (Novos, Atualizações, Revisão da equipe). Só "Empresas" funciona por enquanto (com a contagem); os outros ficam em `INATIVO`; no pé, "Configurações" (pedido do escritório, 23/10/2026: aparecem como no design, apagados, até existirem). Ele recolhe quando uma automação está na tela, para a aba ter espaço, e volta na aba "Central". O botão do topo (ícone `lateral`) **fecha e abre o painel** (pedido do escritório, 23/10/2026): fechado, ele fica com 52 px e só mostra o botão, as iniciais do usuário e os ícones (sem nomes, títulos de seção nem contagem), nas mesmas alturas. Sem cortina: ele **desliza** como o do Plick: abre em 0,2 s e fecha em 0,15 s (`ABRIR_LATERAL`, `FECHAR_LATERAL`), desacelerando no fim; quem manda é o tempo, não o número de passos, então um computador lento só desenha menos quadros (pedido do escritório, vídeo do Plick de 24/10/2026). Nada é refeito: os ícones ficam sempre em `ICONE_X` e os nomes somem quando o painel fica mais estreito que `ESTREITO`; durante o deslize a área principal (`direita`, com `place` dentro de `resto`) fica com largura fixa e só anda junto, e os cartões não se rearrumam (`animando`); ela se ajeita uma vez só, no fim. Mudar a largura a cada passo deformava a tela. No Windows, mesmo só movendo, a tela ficava com pedaços sem desenhar (cada widget é uma janela; vídeo do escritório): durante o deslize o conteúdo vira uma **foto dele mesmo** (`foto_do_conteudo`, Pillow `ImageGrab`, com a escala da tela) sobre a área arredondada, que só anda; a tela de verdade sai do lugar, se rearruma uma vez no fim, debaixo da foto, e aparece. A foto **estica ou encolhe** na largura a cada quadro, como os cartões do Plick, que mantêm as colunas e só mudam de largura; a grade de verdade se rearruma no fim. Nomes que não cabem no item são cortados com "…" (`reticencias`). Submenu, quando houver, abre ali mesmo, embaixo do item, empurrando os de baixo. O conteúdo do painel tem largura fixa no deslize (`lateral_dentro`): só é cortado. Larguras em `LARGURA_LATERAL` e `LARGURA_LATERAL_FECHADA`.
- **Home** (v3.1): primeira tela. Cabeçalho com saudação e competência (‹ › em contorno, "Ver empresas" é o principal); quatro cartões de número (`titulo` sobre `legenda`); quadro "Situação da competência" em cartão elevado, com "feito" em `POSITIVO` sobre `POSITIVO_FUNDO`, "falta" em `TINTA` sobre `CONTAGEM` e "—" em `INATIVO`; embaixo, lado a lado, "Abertas por último" e "Cadastro" ("Tudo certo." em `POSITIVO`). Nome curto da automação no cabeçalho do quadro (`"curto"` no catálogo, quebra em 68 px).
- **Empresas**: título, "3 empresas · 9 automações", ações (Validar cadastro, Recarregar, central.json e o principal "Nova empresa"), busca e cartões (`CompanyCard`) em colunas automáticas de no mínimo 220 px. Clicar no cartão (ou Enter na busca) abre a empresa.
- **Tela da empresa**: "← Empresas" (ou Esc), nome, total de automações, ações Cadastro, Validar e Pasta da empresa; áreas na ordem Fiscal → Contábil → Folha → Revisão, cada uma com contagem e linha; cartões (`AutomationCard`) de no mínimo 260 px com "Abrir ↗". Automação já aberta mostra o selo "Aberta" e o botão "Ir para a aba".
- **Abas** (AutomationTabs): faixa em `PAINEL` acima da área principal, só com alguma automação aberta. Desde a v3.0 a automação é uma página da Central (mesmo processo). As páginas ficam empilhadas no mesmo lugar e trocar de aba só traz a escolhida para a frente (`lift`), sem remontar nada. Em **toda** troca uma **cortina de carregamento** esconde a montagem (pedido do escritório, 23/10/2026: "para cada tela ou parte"): abrir, fechar e trocar de aba cobrem a janela inteira (fundo `PAINEL`); trocar de tela da Central (Empresas ↔ empresa) cobre a área principal e trocar de página só a área dos cartões (fundo `PRINCIPAL`, para os cantos arredondados continuarem). Mostra o destino em `nav` ("Abrindo Estoque", "Cd Produtos", "Página 2 de 4") e "Carregando…" em `legenda`. A troca acontece por baixo e ela sai quando a tela nova já está desenhada, no mínimo 0,15 s. Tela nova da Central: chamar `self.trocar_tela("Título")`, que já põe a cortina. Também ao **maximizar, restaurar ou arrastar a borda** (sai 0,15 s depois do último ajuste) e ao **minimizar** (a janela volta coberta e a cortina sai em seguida). Só a página da frente fica na tela (`mostrar_pagina`): as outras saem do `place`, sem ser destruídas, e não se reajustam a cada mudança de tamanho. "Central" com a casinha, um separador e uma aba "Nome · Empresa" por automação (nome curto, sem o que está entre parênteses; cortado com reticências). A atual em `ELEVADO` com brilho; `×` fecha.

- **Cadastro da empresa** (`FichaEmpresa`, v3.2): janela por cima (`Toplevel`) com os campos em grade, os botões liga/desliga das automações, um `Notebook` com uma aba por EFD ligada (Ligado, Lançamento, Débito, Crédito, Histórico) e os botões de variável embaixo; "Salvar" é o principal.

## Ícone

`icone/central.ico`: o asterisco claro (`TRILHO_TINTA`) sobre o quadrado escuro do trilho (`TRILHO`), cantos arredondados. Vai no `.exe` (`--icon` no `gerar_central.ps1`) e nas janelas (`visual.aplicar`). Para mudar, edite e rode `python icone/gerar_icone.py`.

## Como usar numa automação nova (versão Python: histórico; no Rust, ver "Telas das automações na Central nativa" acima)

1. Junto do import do `cadastro` (que já põe a raiz no `sys.path`):

   ```python
   try:   # visual.py (na raiz): cores e fontes da Central; sem ele a tela fica com o visual padrão do Windows
       import visual
   except ImportError:
       visual = None
   ```

2. Logo depois de criar a janela principal e definir o tamanho, antes de montar qualquer widget:

   ```python
   self.geometry("900x710")   # some uns 70 px na altura por causa do cabeçalho
   if visual:
       visual.aplicar(self, "Nome da Automação")
   ```

3. No botão que faz o trabalho principal (gerar, conferir, comparar), acrescente `style="Destaque.TButton"`. Sem o `visual.py` esse estilo vira um botão comum, então não quebra nada.
4. Não passe cores fixas (`bg=`, `foreground=`) nos widgets. Deixe o tema cuidar. Fontes fixas para log (ex.: `("Consolas", 9)`) podem ficar.
5. Como sempre, acrescente a pasta da automação em `$pastas` no `gerar_central.ps1`.

## Limites do Tk (versão Python: histórico)

- Formas arredondadas são desenhadas em Canvas, sem suavização de borda: as curvas ficam levemente serrilhadas.
- Sem sombra, desfoque nem transparência: sombras são contornos deslocados e as cores com alfa do design já vêm misturadas.
- Canvas criado sem `width` pede uns 380 px de largura. Dentro de uma grade que calcula colunas pela largura (`grade_responsiva`), isso fazia a largura crescer sem parar e o Tk travava ("BadAlloc"): todo Canvas que vai num cartão ou numa grade precisa de `width` (o `Bloco` já nasce com 40).
- Janela de outro processo dentro de um quadro (`-use` do Tk, v2.5 a v2.10) engasgava ao trocar e ao fechar abas. Desde a v3.0 as automações são páginas da própria Central (`PaginaAutomacao`).
- Trocar de tela recriando os widgets na frente do usuário pisca (área vazia, depois os cartões crescendo). A Central monta a tela nova por baixo da atual (`trocar_tela`: `place` + `lower`) e só tira a antiga quando a nova já está desenhada.
- Botões do ttk (os das automações) são retos. Só as peças desenhadas (`Botao`, `Bloco`, cartões, abas) são arredondadas.
- Tema escuro do design ainda não existe (só o claro).
- As janelinhas de aviso e confirmação (`messagebox`, `simpledialog`) e a barra de rolagem do `ScrolledText` continuam as do Windows.
