# Evidências de ferramentas na revisão de subagentes

A revisão de resultados usa a mesma rotina que prepara o resumo de
progresso de sessões. Ela conta todas as chamadas concluídas ou com erro
e formata as 40 mais recentes, na ordem original. O resumo de progresso
continua usando o limite de 16 chamadas.

## PoC no Windows

A PoC chamou a função de produção no Bun 1.4.5 com históricos sintéticos
já em memória. Cada mediana usa cinco processos por versão, em ordem
alternada, com cinco chamadas de aquecimento sobre um único resultado
e uma coleta de lixo antes do lote. O pico de RSS inclui a inicialização.

| Histórico | Resumos por lote | Pico de RSS | CPU por resumo | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| 120 chamadas com resultados ASCII de cerca de 50 KiB | 16 | 136,39 → 84,85 MiB | 1,67 → 0,044 ms | 358,71 → 4,41 ms |
| 120 chamadas com resultados Unicode de cerca de 50 KiB | 16 | 151,77 → 86,11 MiB | 16,25 → 0,046 ms | 574,13 → 4,22 ms |
| Oito chamadas com resultados curtos | 16.000 | 116,73 → 117,65 MiB | 0,0078 → 0,0049 ms | 148,25 → 98,98 ms |

Para estimar a CPU por resumo com resultados longos, foram usados três
processos por versão e cenário, com lotes de 75 resumos na referência e
7.500 na versão nova. O tempo de CPU variou entre processos, especialmente
no cenário ASCII. As duas versões produziram o mesmo SHA-256 do resumo
em todas as amostras. A PoC mede a preparação local das evidências.

## Validação

O teste de regressão verifica a seleção das chamadas, o limite mínimo,
a ordem, o código de saída e o recorte Unicode de uma mensagem de erro.
Passaram 77 testes de revisão e stop-loss, o cenário de integração
que grava o veredito do subagente e o `bun run check`. A revisão usa
a rotina compartilhada por padrão.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo arquivo
`subagent-review.ts` anterior à mudança.

```sh
bun script/benchmark-stop-loss-digest.ts review-ascii 16 "<baseline>"
bun script/benchmark-stop-loss-digest.ts review-ascii 16
bun script/benchmark-stop-loss-digest.ts review-unicode 16 "<baseline>"
bun script/benchmark-stop-loss-digest.ts review-unicode 16
bun script/benchmark-stop-loss-digest.ts review-short 16000 "<baseline>"
bun script/benchmark-stop-loss-digest.ts review-short 16000
```

As amostras e as duas versões da rotina de revisão estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/subagent-review-digest/`.
