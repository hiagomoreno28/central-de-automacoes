# Central de Automações

App nativo (Rust + egui) do escritório contábil, para Windows, que reúne as automações feitas em volta do Sistema Domínio: geração dos TXT de importação (EFD Contribuições, EFD ICMS, estoque, recuperação judicial, extratos), relatórios da folha, conciliações e revisões do balancete.

- **Programa:** `nativo/` (arquitetura e comandos em `nativo/LEIAME.md`). Gerar e instalar: `gerar_nativo.ps1`.
- **Dados das empresas:** só no computador, em `%LOCALAPPDATA%\Central de Automacoes\dados` (`dados_locais.ps1`). O `raiz.txt` do programa aponta para essa pasta. A Central copia essa pasta uma vez por dia (`nucleo::copia`, em Configurações). Automação nova que grava ali: `.json` na pasta dela e o que estiver em `alvos` já entram na cópia; outro tipo de arquivo precisa entrar em `no_escopo`, com teste.
- **Regras gerais:** `cadastro/geral/`; o formato do cadastro está em `cadastro/LEIAME.md`.
- **Automações:** cada pasta (`Efd Icms/`, `Revisão/Folha/`...) tem um `CONTEXTO.md` com as entradas, as regras e os testes dela. O catálogo é o `nativo/crates/nucleo/src/catalogo.json`.
- **Telas:** Mês (tarefas do fechamento por empresa), Empresas, Análise, busca com Ctrl+K, cadastro da empresa, "Fechar o mês em lote" e "Emitir balancete".
- **Expansão** (empresa, perfil ou automação nova): seguir o `EXPANSAO.md` e atualizá-lo no fim.
- **Visual:** `ESTILO.md`. **Versões:** `docs/versoes/`.
- A Central nasceu em Python (tkinter) e foi reescrita em Rust; as gravações do que o Python fazia são o gabarito dos testes de paridade (`nativo/crates/gravado`).

As empresas citadas nos testes e documentos (Tecmobil, Cd Produtos, Gabardine, C D F, Perrone Móveis) são fictícias.
