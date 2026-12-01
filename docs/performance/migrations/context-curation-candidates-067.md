# Seleção de mensagens na curadoria de contexto

Quando a curadoria de contexto está habilitada, o backend busca até
12 blocos candidatos a partir do mais recente, atrás das duas últimas
solicitações do usuário. Ele verifica se as ferramentas são de leitura e
terminaram antes de serializar o bloco para conferir seu tamanho.
O resultado mantém a ordem cronológica e o limite de 1.200 unidades UTF-16
por bloco serializado.

## PoC no Windows

O benchmark chama a função de produção no Bun 1.4.5 com históricos
sintéticos já em memória. Cada lote tem três processos por versão em
ordem alternada, dez chamadas de aquecimento sobre o histórico curto e
coleta de lixo antes da medição. O pico de RSS inclui a inicialização.

| Histórico | Seleções por lote | Pico de RSS | CPU por seleção | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| 72 respostas longas de leitura, seguidas de 16 curtas elegíveis | 50 | 137,14 → 91,53 MiB | 4,38 → 0,042 ms | 268,61 → 2,77 ms |
| 72 respostas longas de edição, inelegíveis | 50 | 143,87 → 89,94 MiB | 4,04 → cerca de 0,001 ms | 262,31 → 0,42 ms |
| Oito respostas curtas elegíveis | 16.000 | 136,17 → 142,88 MiB | 0,026 → 0,023 ms | 826,00 → 560,62 ms |

A CPU da versão nova ficou abaixo da resolução do contador em ambos
os lotes de 50 seleções. Em três processos por cenário com 20 mil
seleções, a mediana registrou 844 ms com leituras e 16 ms com edições.
A estimativa de 0,001 ms fica próxima da resolução do contador.
As duas versões selecionaram os mesmos IDs na mesma ordem em todas as
amostras. A PoC mede apenas a seleção local de candidatos.

## Validação

O teste de regressão cobre o limite e a ordem de candidatos, a proteção
das duas solicitações mais recentes e a exclusão de blocos longos,
pendentes ou com ferramentas de edição. Passaram 21 testes focados
e o `bun run check`. A curadoria usa o seletor otimizado por padrão
quando a opção experimental é habilitada.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho
do arquivo `context-curation.ts` anterior à mudança.

```sh
bun script/benchmark-context-curation.ts older 50 "<baseline>"
bun script/benchmark-context-curation.ts older 50
bun script/benchmark-context-curation.ts ineligible 50 "<baseline>"
bun script/benchmark-context-curation.ts ineligible 50
bun script/benchmark-context-curation.ts short 16000 "<baseline>"
bun script/benchmark-context-curation.ts short 16000
```

As versões comparadas e as amostras da implementação final
(`final-*.json`) estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/curation-candidates/`.
