# Conferência da integração da Folha no Balancete

## Objetivo
Parte da Central nativa (Rust) que confere se os **débitos e créditos** das contas de folha no **balancete** (PDF do Domínio) batem com os **relatórios da folha** (PDFs do Domínio).

## Interface
- "Abrir pasta da competência": lê todos os PDFs da pasta e das subpastas. Identifica o tipo pelo nome; o arquivo com "balancete" no nome vira o balancete.
- Vários PDFs do mesmo tipo (um por empresa) são **somados**, para bater com o balancete consolidado.
- CONFERIR → aba "Conferência": conta, lado, balancete, relatórios, diferença, status (OK / DIVERGENTE / SEM DADOS / CONTA NÃO ENCONTRADA) e obs. Tolerância 0,01.
- Avisa se a competência do balancete for diferente da dos relatórios.
- Aba "Contas do balancete": analíticas com movimento e sem regra ficam em laranja; duplo clique = nova conferência.
- "Ver texto" > selecionar rótulo > "Criar valor" (pergunta coluna e linha). Exportar CSV (`;`, abre no Excel).

## Leitura dos PDFs
- O Domínio escreve uma cópia da descrição em cinza quase branco (cor 0,94) nas linhas zebradas, por cima do código. `visivel()` descarta caracteres claros antes de extrair o texto (sem isso as linhas zebradas eram perdidas).
- Balancete: `código classificação descrição saldo_ant[D/C] débito crédito saldo_atual[D/C]`.
- Relação da Folha: linhas `Empregados: N Total:` e `Contribuintes: N Total:`, colunas Salário | Out.Prov. | Sal.Fam. | INSS | IRRF | Out.Desc. | Líquido | FGTS.
- Férias: `Total da empresa:` tem duas linhas: proventos e, na linha de baixo, descontos e líquido (`"linha": 1`).
- Rescisões: `Total da empresa:` Saldo FGTS | Salário | Proventos | Descontos | Líquido | FGTS rescisório.

## Regras (`regras.json`)
- `valores`: `relatorio`, `rotulo`, `coluna` (1 = 1º número, -1 = último), `linha` (0/1), `ocorrencia`.
  Por empregado: `data_no_mes` = n → soma as linhas de empregado cuja n-ésima data é da competência do balancete (férias: 2ª data = início do gozo; valores `ferm_*`).
- `conferencias`: `conta`, `lado` (`debito` / `credito` / `c-d` = crédito − débito do mês), `formula` (valores, + - * /, `saldo_anterior`/`saldo_atual` da conta, C positivo), `obs`.
  Alternativas com `|`: vale a que chegar mais perto (ex.: com ou sem o pagamento do mês anterior já lançado).
