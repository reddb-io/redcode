# Preparação de evidências para avaliar o progresso da sessão

O backend conta todas as chamadas de ferramenta que terminaram, inclusive
as que retornaram erro. Ele formata apenas as 16 mais recentes para o
resumo e mantém a ordem cronológica. Para abreviar texto, percorre só os
pontos de código Unicode que entram no trecho exibido.

## PoC no Windows

O benchmark chamou a função de produção no Bun 1.4.5 com histórico sintético
já carregado. Cada mediana usa cinco processos por versão em ordem alternada,
com cinco operações de aquecimento sobre uma única chamada e uma coleta de
lixo antes do lote medido. O pico de RSS inclui inicialização e aquecimento.

| Histórico | Resumos por lote | Pico de RSS | CPU por resumo | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| 96 chamadas com resultados ASCII de cerca de 50 KiB | 6 | 122,75 → 82,31 MiB | 4,38 → 0,018 ms | 115,38 → 1,36 ms |
| 96 chamadas com resultados Unicode de cerca de 50 KiB | 6 | 137,86 → 82,89 MiB | 16,25 → 0,024 ms | 181,72 → 1,30 ms |
| Oito chamadas com resultados curtos | 16.000 | 116,88 → 116,94 MiB | 0,0059 → 0,0049 ms | 152,73 → 106,36 ms |

Nos lotes de seis resumos, a CPU da versão nova ficou abaixo da resolução
do contador no Windows. Para estimar CPU por resumo, foram usados lotes
suplementares de 100 chamadas à referência e 6.000 à versão nova, com
três processos por variante e cenário. Os valores dividem a mediana do
tempo de CPU do lote pelo número de resumos. No controle curto, a diferença
de CPU ficou próxima da resolução do contador no lote inteiro.

O SHA-256 do resumo coincidiu em todas as amostras de cada cenário.
A medição cobre a montagem do resumo, com o histórico já em memória.

## Validação

O teste de regressão verifica a contagem, a ordem das 16 chamadas
mais recentes e os trechos com pares substitutos e substitutos UTF-16
isolados. Chamadas ainda em execução ficam fora do resumo. Passaram
os 80 testes de stop-loss, avaliação de metas e revisão de subagentes,
além do `bun run check`. O backend usa o novo caminho por padrão.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho
do arquivo anterior à mudança.

```sh
bun script/benchmark-stop-loss-digest.ts ascii 6 "<baseline>"
bun script/benchmark-stop-loss-digest.ts ascii 6
bun script/benchmark-stop-loss-digest.ts unicode 6 "<baseline>"
bun script/benchmark-stop-loss-digest.ts unicode 6
bun script/benchmark-stop-loss-digest.ts short 16000 "<baseline>"
bun script/benchmark-stop-loss-digest.ts short 16000
```

As amostras individuais e as versões comparadas estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/stop-loss-digest/`.
