# Corte de Markdown no limite de bytes do webfetch

O conversor encontra o fim do prefixo que cabe no orçamento UTF-8
percorrendo os pontos de código da string. Em ASCII, corta diretamente
pelo índice de bytes. A conversão preserva o limite de 5 MiB e o espaço
reservado para fechar a sintaxe Markdown.

## PoC no Windows

O benchmark rodou o conversor de produção no Bun 1.4.5 com HTML sintético
já carregado. Cada mediana usa cinco processos por variante em ordem
intercalada. Cada processo fez cinco conversões de aquecimento com um
artigo curto e uma coleta de lixo antes do lote medido. O pico de RSS
inclui a inicialização e o aquecimento. A CPU soma tempo de usuário e sistema.

| HTML | Conversões por lote | Pico de RSS | CPU por lote | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| Bloco de código ASCII, 5 MiB | 1 | 558,54 → 77,38 MiB | 2.671 → 63 ms | 2.921,03 → 81,10 ms |
| Bloco de código Unicode, 5 MiB | 1 | 333,63 → 102,98 MiB | 733 → 78 ms | 887,44 → 94,43 ms |
| Artigo, 106 KiB | 180 | 82,72 → 80,80 MiB | 202 → 108 ms | 1.653,78 → 1.653,13 ms |

A CPU variou entre processos no controle com artigo, onde a duração
ficou estável. Os hashes SHA-256 da saída foram iguais em todas as
amostras de cada cenário. O benchmark também verifica o limite de
bytes e o fechamento dos blocos de código.

## Validação

O teste de regressão cobre caracteres UTF-8 de um a quatro bytes
e substitutos UTF-16 isolados na fronteira. Os testes de orçamento
também verificam blocos e trechos de código que precisam ser fechados
quando o espaço disponível acaba. Passaram os 106 testes de webfetch
e orçamento de Markdown e o `bun run check`. O corte otimizado é o
caminho padrão do conversor.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho
do arquivo anterior à mudança.

```sh
bun script/benchmark-webfetch-markdown-budget.ts ascii 1 "<baseline>"
bun script/benchmark-webfetch-markdown-budget.ts ascii 1
bun script/benchmark-webfetch-markdown-budget.ts unicode 1 "<baseline>"
bun script/benchmark-webfetch-markdown-budget.ts unicode 1
bun script/benchmark-webfetch-markdown-budget.ts article 180 "<baseline>"
bun script/benchmark-webfetch-markdown-budget.ts article 180
```

As amostras `final-*.json` e as duas versões do conversor estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/webfetch-markdown-byte-budget/`.
