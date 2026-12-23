# Central de Automações

App nativo (Rust + egui, em `nativo/`) que reúne as automações contábeis/fiscais do escritório (Sistema Domínio). Visão geral em `CONTEXTO.md`.

## Dados das empresas ficam fora do repo

**Este repositório é público.** Desde 23/12/2026 ele não guarda dado de cliente. Cadastro das empresas, históricos, `central.json` e fechamento ficam só no PC, em `%LOCALAPPDATA%\Central de Automacoes\dados`, preparada pelo `dados_locais.ps1` (chamado pelo `gerar_nativo.ps1`). No repo ficam o código, `cadastro/geral` e o `_modelo`.

- **Nunca** commitar nome, CNPJ, conta bancária, telefone ou e-mail de cliente ou fornecedor: nem em teste, documento, nota de versão, nome de branch, mensagem de commit, PR, issue ou imagem. Valor, saldo, número de nota e código de conta tirados de arquivo real também não entram. Usar as empresas fictícias que já existem (Tecmobil, Cd Produtos, Gabardine, C D F, Perrone Móveis).
- Empresa nova ou mudança no cadastro de uma empresa: é feita nos dados do PC (tela de cadastro da Central ou os JSON da pasta), não por PR.

## Antes de qualquer expansão

Empresa nova, perfil novo (Simples, Presumido), automação nova ou automação que passa a ler outro tipo de arquivo: **ler `EXPANSAO.md` primeiro e seguir o checklist**. No fim, **atualizar o `EXPANSAO.md`** com o que mudou ou se aprendeu, no mesmo PR.

## Referências
- Cadastro das empresas: `cadastro/LEIAME.md`
- Visual: `ESTILO.md`
- Versões: `docs/versoes/README.md`
- Central nativa: `nativo/LEIAME.md`
- Testes: `cargo test` em `nativo/` (o Actions "Nativo" roda também `cargo fmt --check` e `cargo clippy --all-targets -- -D warnings`)
- Programa: `gerar_nativo.ps1` (Windows; precisa rodar de novo sempre que o código mudar)
