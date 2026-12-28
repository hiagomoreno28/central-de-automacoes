# v5.34: cópia de segurança dos dados

**Data:** 28/12/2026 · **PR:** este

## O que mudou
Os dados das empresas ficam só no computador, sem cópia em outro lugar. Agora a Central faz a cópia, em **Configurações**:
- **Automática:** uma por dia, ao abrir a Central. Ficam as 30 mais novas.
- **Fazer cópia agora:** as feitas pelo botão não são apagadas.
- **Segunda pasta** (opcional): na rede ou num pendrive. Cada computador tem a sua pasta lá dentro. Se ela não estiver ligada, a Central avisa e a cópia fica neste computador.
- **Restaurar:** escolhe uma cópia, ou um arquivo de outra pasta. Antes, a Central guarda uma cópia de como está. Se um arquivo não puder ser gravado, os já trocados voltam ao que eram.

**O que entra:** cadastro das empresas, `central.json`, históricos, fechamento, decisões dos apontamentos e a calibração do robô. Não entram as regras gerais nem o `_modelo`, que vêm com o programa, nem os arquivos dos clientes (PDFs, planilhas, TXT).

**Onde fica:** pasta `copias`, ao lado da `dados`. Cada cópia é um `.zip`, lido de volta e conferido antes de valer. A segunda pasta fica no `copia.json`, arquivo novo na pasta dos dados. Nenhum arquivo que já existia mudou de formato.

Restaurar não apaga o que foi criado depois da cópia e pede para fechar antes as automações abertas.

**Versão** da Central nativa: 5.34.0.

## Testes
- `nucleo::copia`: o que entra, nome perigoso no `.zip`, cópia estragada, restaurar, erro no meio, limpeza das velhas e segunda pasta.
- Conferido no Linux com empresas fictícias: apagada uma empresa e estragado um fechamento, restaurar deixou os dados idênticos.

## Pendente
- Conferir no Windows, com as janelas de escolher a pasta e o arquivo.
- As cópias não têm senha: quem abre a pasta lê os dados. Vale para a segunda pasta também.
