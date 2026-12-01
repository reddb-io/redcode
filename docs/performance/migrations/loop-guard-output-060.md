# Comparação de resultados no detector de repetição de ferramentas

Antes de executar uma ferramenta, o backend examina as mensagens desde o
último pedido do usuário. O detector passa a converter resultados compostos
em texto sob demanda e reutiliza o texto dentro da mesma avaliação. Resultados
com um único trecho de texto entram diretamente na comparação.

## PoC no Windows

O benchmark rodou no Bun 1.4.5 com a função de produção anterior e a atual.
Cada cenário usa cinco processos por variante, em ordem alternada, com
três avaliações de aquecimento e uma coleta de lixo antes do lote medido.
O pico de RSS inclui o processo inteiro, do início ao fim.

| Histórico sintético | Avaliações por lote | Pico de RSS | CPU por lote | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| 64 resultados com texto e URI de arquivo de 512 KiB | 16 | 342,13 → 119,55 MiB | 93 ms → abaixo da resolução | 148,00 → 0,61 ms |
| Mesmo histórico e cinco chamadas idênticas mais recentes | 16 | 311,16 → 121,05 MiB | 77 ms → abaixo da resolução | 132,84 → 0,95 ms |
| 64 resultados com um texto curto cada | 4.096 | 94,86 → 94,64 MiB | 16 → 15 ms | 51,26 → 29,16 ms |

Uma rodada suplementar com 16 mil avaliações na versão nova registrou
141 ms e 391 ms de CPU nos dois cenários com arquivos, respectivamente.
Isso equivale a 0,009 e 0,024 ms por avaliação, frente a 5,81 e 4,81 ms
na referência. No cenário com textos curtos, a diferença de CPU ficou
na resolução do contador. A PoC mede a decisão sobre mensagens já
carregadas, antes da execução da ferramenta.

## Validação

Cada avaliação verificou a decisão esperada. O cenário de repetição
conferiu a mensagem de correção e o trecho do resultado citado.
O teste de regressão cobre a comparação e a citação de um resultado com
texto e arquivo, incluindo o caso em que uma mudança na URI interrompe
a sequência de resultados iguais. Passaram os 69 testes do detector
de repetição e da rotina de interrupção de sessões sem progresso, além
de dois cenários de integração do executor de sessão e do `bun run check`.
O backend usa o novo caminho por padrão.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho do
arquivo `loop-guard-v2.ts` anterior à mudança.

```sh
bun script/benchmark-loop-guard-output.ts mixed 16 "<baseline>"
bun script/benchmark-loop-guard-output.ts mixed 16
bun script/benchmark-loop-guard-output.ts repeat 16 "<baseline>"
bun script/benchmark-loop-guard-output.ts repeat 16
bun script/benchmark-loop-guard-output.ts short 4096 "<baseline>"
bun script/benchmark-loop-guard-output.ts short 4096
```

As amostras e as duas versões do arquivo estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/loop-guard-output/`.
