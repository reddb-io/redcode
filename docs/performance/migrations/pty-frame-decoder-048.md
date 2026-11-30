# PTY-FRAME-DECODER-048 — quadros do terminal persistente

O decodificador usa o cabeçalho para reservar um único buffer quando
o corpo chega fragmentado e escreve cada pedaço no offset final. Um
quadro completo no mesmo bloco continua saindo como uma visão do
buffer de entrada. Cabeçalhos divididos usam um buffer de quatro bytes.

## PoC no Windows

O Bun 1.4.5 executou o decodificador usado nas conexões com o daemon.
A fixture entregou blocos em memória e conferiu o conteúdo e a ordem
de todos os quadros. A medição cobre o decodificador e essa conferência.
O processo carrega as duas variantes pelo mesmo mecanismo. As medianas
são de três processos por variante, em ordem alternada.

| Cenário | Fluxos por processo | Pico de RSS | CPU | Tempo |
| --- | ---: | ---: | ---: | ---: |
| 1 quadro de 6 MiB em blocos de 16 KiB | 10 | 309,85 → 108,92 MiB | 376 → <16 ms | 1.340,76 → 26,31 ms |
| 1 quadro de 6 MiB em blocos de 64 KiB | 16 | 287,04 → 107,83 MiB | 31 → <16 ms | 553,94 → 29,97 ms |
| 1 quadro de 256 KiB em blocos de 16 KiB | 512 | 106,97 → 77,29 MiB | 30 → <16 ms | 190,03 → 30,39 ms |
| 64 quadros de 128 bytes em um bloco | 1.000 | 73,91 → 73,03 MiB | 15 → 15 ms | 24,96 → 24,92 ms |

O contador de CPU retornou zero nas medianas do candidato para quadros
fragmentados, abaixo da resolução observada no Windows. A rodada final
substituiu a preliminar, que carregava as duas variantes por mecanismos
diferentes.

## Validação

Passaram 18 testes do Core e 6 testes do servidor, incluindo terminal
nativo, HTTP, WebSocket e transferência entre instâncias do servidor.
Três testes do servidor ficaram pulados pelo filtro de plataforma.
Os dois testes HTTP/WebSocket do Windows agora usam o catálogo de
modelos offline para respeitar o bloqueio de rede da suíte.
O comparativo confirmou as mesmas saídas e erros em 6 mil fluxos,
que entregaram 43.756 quadros.
O `bun run check` passou com lint e 27 tarefas de checagem de tipos.

## Reprodução

Em `packages/core`, execute
`bun script/benchmark-pty-frame-decoder.ts 6291456 16384 1 10`.
Os argumentos são tamanho do quadro, tamanho do bloco, quadros por
fluxo e repetições. Para medir o controle, passe `daemon-baseline.ts`
como quinto argumento. O snapshot, as amostras finais `final-*.json`
e o comparativo estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/pty-frame-decoder/`.
