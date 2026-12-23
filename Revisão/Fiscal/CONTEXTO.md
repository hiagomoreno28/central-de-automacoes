# Revisão Fiscal × Balancete

## Objetivo
Confere se a apuração fiscal do mês chegou certa ao balancete e se os impostos do mês anterior foram pagos. Só existe em Rust (`nativo/crates/automacoes/src/revisao_fiscal/`).

## Arquivos do mês
Tudo em `{pasta da empresa}\AAAA\MM-AAAA` (a mesma pasta das EFDs):
- o PDF da apuração do ICMS (E110) e, se a empresa tem IPI, o da apuração do IPI: achados como na EFD ICMS;
- o recibo da EFD Contribuições: achado como na EFD Contribuições;
- o balancete do Domínio em PDF: o mais recente com "BALANCETE" no nome (trechos em `balancete` do `cadastro/geral/revisao_fiscal.json`), ou o escolhido em "Escolher balancete...".

## Regras
1. **Apuração × balancete.** Os lançamentos que o TXT de cada EFD levaria ao Domínio saem das próprias automações (`efd_icms::apurar`, `efd_contribuicoes::apurar`: mesmas regras, contas e PDFs). Para cada conta (código reduzido do TXT), o débito e o crédito esperados são comparados com o débito e o crédito do balancete:
   - igual (tolerância 0,01): INFO "confere";
   - zero no balancete: ERRO, TXT não importado?;
   - o dobro: ERRO, TXT importado duas vezes?;
   - a menos: ERRO, lançamento a menos ou valor digitado errado;
   - a mais no lado da baixa (débito do passivo, crédito do ativo): INFO (pagamento, compensação);
   - a mais no outro lado (resultado, entrada do passivo/ativo): ATENÇÃO, lançamento manual ou de outra origem.
2. **Pagamento no mês seguinte** (`liquidacao` no `revisao_fiscal.json`: ICMS, IPI só com o marcador `ipi`, PIS, COFINS, INSS e FGTS). A conta do papel vem do `contas.json` (classificação, código ou nome). O saldo credor do mês anterior tem de sair no mês; pagamento = débitos da conta menos os débitos que a própria apuração leva (compensação). Saldo sem pagamento, ou pago em parte, é ATENÇÃO, com "o saldo só cresce" quando o saldo atual passou do anterior. Saldo devedor no passivo é ATENÇÃO (pago a mais, em duplicidade, ou apuração não lançada). Papel sem conta: INFO "não configurado".
- EFD não ligada para a empresa: INFO. PDF da EFD que falta: ATENÇÃO "não conferida", e a revisão segue com o resto.
- Balancete de outra competência: ERRO. Balancete consolidado: INFO (outra empresa do consolidado pode lançar nas mesmas contas).

## Tela
Empresa (a aberta pela Central), competência, "Escolher balancete...", REVISAR e Exportar CSV. Abas: Apontamentos (só os problemas, ou tudo), Por conta (EFD × balancete, débito e crédito) e Registro. Cada REVISAR grava `revisao_fiscal_historico.json` (`{empresa: {"MM/AAAA": {erros, atencao, info, balancete, revisado_em}}}`), que dá o "feito" da tarefa do Mês.

## Testes
`cargo test -p automacoes --lib revisao_fiscal` (dentro de `nativo/`): soma dos TXT por conta, cada caso do movimento e do pagamento, e a revisão inteira com um cadastro de mentira (as EFDs pelas regras do `cadastro/geral` do repo, leitores de PDF trocados por textos).
