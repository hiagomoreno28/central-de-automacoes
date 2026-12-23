# v5.17 — Dados das empresas fora do repositório

**Data:** 23/12/2026 · **PR:** este

Pedido do escritório: tirar do repositório os dados das empresas e os sensíveis e guardar isso localmente, nos dados do app no computador.

## O que mudou
- **Pasta de dados local:** `%LOCALAPPDATA%\Central de Automacoes\dados`, com as mesmas pastas e o mesmo formato de antes (cadastro das empresas, históricos, `central.json`, fechamento, receitas e regras editadas). O `raiz.txt` do programa aponta para ela.
- **`dados_locais.ps1`** (novo, chamado pelo `gerar_nativo.ps1`): cria a pasta, traz as empresas na primeira vez ou com `-Origem <pasta>` e confere cada cópia. Não troca o que já está nos dados; só `cadastro/geral`, o `_modelo` e o `LEIAME.md` do cadastro vêm do repositório a cada versão.
- **Saíram do repositório** os cadastros das empresas, os históricos das automações, o `central.json` e as listas de empresas da Folha e das EFDs. O `.gitignore` e o teste `repo_sem_dados_de_empresa` impedem a volta.
- **Testes, gravações e documentos** com nomes, CNPJs, contas, telefones e e-mails fictícios.
- **`CENTRAL_DADOS`**: variável com a pasta de dados, para o `cargo run` e os testes com arquivo real.

## Atualizar um computador que já usa a Central
1. Fechar a Central e copiar a pasta antiga (cadastro, históricos, fechamento) para fora do repositório.
2. Baixar esta versão e rodar `gerar_nativo.ps1 -Origem <cópia>`.
3. Conferir na Central as empresas e o histórico antes de apagar a cópia.

## Pendências
- A pasta de dados não tem cópia na nuvem: precisa de backup.

## Testes
- `cargo test`, `cargo fmt --check` e `cargo clippy --all-targets -- -D warnings` em `nativo/`.
- `dados_locais.ps1` no PowerShell 7: primeira vez, com origem, repetido sem trocar o que foi mudado e com origem errada.
