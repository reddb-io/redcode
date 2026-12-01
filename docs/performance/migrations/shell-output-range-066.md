# Leitura paginada da saída do shell

O backend lê direto no buffer da página, a partir do cursor em bytes.
Ele retorna apenas os bytes já gravados e fecha o arquivo após a leitura.
A mesma rotina serve à paginação e à seleção do trecho final da saída.

## PoC no Windows

O benchmark comparou os dois leitores no Bun 1.4.5. Cada processo usou
um arquivo sintético de 16 MiB já gravado e aquecido no cache do sistema,
com oito leituras simultâneas por lote. Antes da medição, cada leitor
foi comparado byte a byte com a entrada em 17 posições, incluindo uma
leitura curta no fim do arquivo. O pico de RSS inclui a inicialização e
o aquecimento. A CPU soma os tempos de usuário e sistema.

| Página | Lotes de oito leituras | Pico de RSS | CPU do conjunto | Tempo do conjunto |
| --- | ---: | ---: | ---: | ---: |
| 64 KiB | 160 | 138,87 → 126,73 MiB | 31 → 31 ms | 113,60 → 70,62 ms |
| 64 KiB | 1.600 | 181,16 → 145,73 MiB | 375 → 188 ms | 1.021,23 → 609,99 ms |
| 1 MiB | 36 | 208,07 → 183,10 MiB | 79 → 16 ms | 251,62 → 61,29 ms |

Os lotes iniciais têm cinco processos por versão, em ordem intercalada.
O conjunto de 1.600 lotes tem três processos por versão e foi usado
para medir melhor a CPU de páginas de 64 KiB. As duas versões leram
o mesmo número de bytes em todas as amostras.

## Validação

Os testes cobrem leitura parcial no fim do arquivo, retomada depois que
novos bytes chegam, arquivo ausente e pedido vazio. O teste de integração
confirma o cursor em bytes do serviço do shell e a leitura de uma página
final com texto Unicode. Passaram 15 testes do shell e quatro testes
de integração de paginação e truncamento, além do `bun run check`.
O backend usa o leitor direto por padrão.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho
de `read-range-baseline.ts`, extraído da versão anterior de `shell.ts`.

```sh
bun script/benchmark-shell-output-range.ts 65536 1600 8 "<baseline>"
bun script/benchmark-shell-output-range.ts 65536 1600 8
bun script/benchmark-shell-output-range.ts 1048576 36 8 "<baseline>"
bun script/benchmark-shell-output-range.ts 1048576 36 8
```

As versões comparadas e as amostras estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/shell-output-range/`.
