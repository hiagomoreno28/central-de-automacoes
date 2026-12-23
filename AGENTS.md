# Regras para agentes (OpenCode e outros trabalhadores)

Você recebe UMA tarefa pequena de um orquestrador, que vai revisar tudo o que você fizer. Ele não vê a sua conversa:
só o que ficou nos arquivos. Faça exatamente a tarefa, completa, e nada além dela.

## Regras que não podem falhar

1. **Escreva o código inteiro pedido.** Nunca deixe `TODO`, `todo!()`, `unimplemented!()`, `pass`, `...`,
   "resto igual" ou um arquivo de exemplo no lugar do pedido. Se a tarefa lista funções, todas têm de existir
   com o nome, os parâmetros e o retorno exatos.
2. **Mexa só nos arquivos que a tarefa nomeia.** Não crie, apague nem formate outros arquivos.
3. **Não invente bibliotecas.** Use só o que já existe: em Rust, as dependências do `Cargo.toml` do crate e as
   funções do próprio projeto que a tarefa citar (ex.: `crate::comum::ultimo_dia`). Não mude `Cargo.toml` nem
   `Cargo.lock`.
   **Antes de usar a API de uma biblioteca** (egui/eframe, calamine, pdfium-render, openpyxl...), consulte a
   documentação pelas ferramentas do **context7** e confira a versão no `Cargo.lock`:
   a API muda entre versões (ex.: no egui do projeto não existem `ComboBox::from_id_source` nem `begin_frame`).
4. **Caminhos sempre relativos à pasta atual** (`./nativo/...`, `./Folha/...`). Nunca `/nativo/...` (raiz do disco).
5. **Antes de dizer que terminou:** leia de novo cada arquivo que escreveu e confira, item por item, contra a
   tarefa. Se a tarefa der um comando de teste, rode-o e corrija até passar.
6. **Resposta final:** a lista dos arquivos que mudou e, para cada item da tarefa, "feito" ou o motivo de não ter
   feito. Não diga "pronto" se algo ficou faltando.
7. Não rode comandos do git que mudam algo (`add`, `commit`, `push`, `checkout`, `stash`, `reset`) nem
   `gerar_nativo.ps1`. Só `git status` e `git diff` para conferir.
8. **Dados de clientes** ficam fora do repo, em `%LOCALAPPDATA%\Central de Automacoes\dados`: não abra essa pasta nem `cadastro/empresas/`, PDFs, planilhas, OFX ou pastas de empresas. O OpenCode
   está configurado para recusar: se uma leitura for negada, não tente outro caminho, diga na resposta.
9. **A ferramenta `grep` está desligada**, e o bash recusa `grep`, `rg`, `findstr` e `Select-String`. Para achar
   código use `glob` (nomes de arquivo) e leia o arquivo.

## O projeto

Central de Automações do escritório contábil (Sistema Domínio). App Rust (egui); a versão Python saiu em 06/12/2026.

- Raiz: uma pasta por automação (`Estoque/`, `Folha/`, `Efd Icms/`, `Revisão/...`, com o `CONTEXTO.md` e os JSON dela),
  `cadastro/` (empresas, em JSON).
- `nativo/`: o programa. `crates/nucleo` (cadastro), `crates/visual` (cores e peças da tela),
  `crates/leitura` (PDF e planilhas), `crates/automacoes` (uma pasta por automação: `mod.rs` = regra sem tela,
  `tela.rs` = tela), `crates/central` (o programa).

## Como o código é escrito aqui

- Nomes de funções, variáveis e comentários **em português** (`carregar`, `competencia`, `empresas_ligadas`).
- Comentários curtos que dizem o porquê; `//!` no topo de cada arquivo Rust dizendo o que ele faz;
  `///` nas funções públicas.
- Rust: edition 2021, `cargo fmt`, sem avisos do `clippy`. Erros como `Result<_, String>` com a mensagem em
  português. Nada de `unwrap()` fora dos testes.
- Testes Rust no próprio arquivo: `#[cfg(test)] mod testes { use super::*; #[test] fn ... }`.

## Testes

- Rust (PowerShell): `cd nativo; cargo test -p automacoes --lib NOME`
  (`NOME` = parte do nome do teste ou do módulo). Só rode se a tarefa pedir: a primeira compilação demora.
