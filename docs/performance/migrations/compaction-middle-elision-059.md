# Recorte de textos grandes na compactação do contexto

O backend encontra os limites do recorte percorrendo os pontos de código
Unicode nas duas extremidades. Isso elimina a montagem de um array com o texto
inteiro. O início, o fim e a estimativa de tokens do trecho omitido são preservados.

## PoC no Windows

O benchmark chamou a função de produção no Bun 1.4.5, carregando o arquivo
anterior ou o atual. Cada mediana usa cinco processos por cenário e variante,
em ordem alternada. Cada processo fez três chamadas de aquecimento, seguidas
de uma coleta de lixo e 32 chamadas medidas com orçamento de 8 mil tokens.
Cada chamada comparou o recorte completo com o resultado esperado.

| Entrada | Pico de RSS | CPU (usuário + sistema) | Tempo de 32 recortes |
| --- | ---: | ---: | ---: |
| ASCII, 2,03 MiB | 547,28 → 220,21 MiB | 1.562 ms → abaixo da resolução | 2.284,60 → 3,08 ms |
| Unicode, 2,61 MiB | 620,31 → 218,25 MiB | 1.141 ms → abaixo da resolução | 1.406,03 → 4,23 ms |

Em uma medição suplementar com 3.200 chamadas da versão nova, a CPU registrou 203 ms com
ASCII e 297 ms com Unicode, ou cerca de 0,063 e 0,093 ms por chamada.
O pico de RSS inclui a inicialização do processo e o aquecimento. Os tempos
medem o recorte em memória e a comparação do resultado.

## Validação

Passaram os 40 testes de compactação, o cenário de integração que recorta
uma solicitação de compactação rejeitada pelo provedor e o `bun run check`.
O teste de regressão
cobre caracteres suplementares, substitutos UTF-16 isolados e o encontro
dos limites de um recorte. A função otimizada é o caminho padrão do backend.

## Reprodução

Execute em `packages/core`. Substitua `<baseline>` pelo caminho para o
arquivo de compactação anterior à mudança.

```sh
bun script/benchmark-compaction-elision.ts ascii 32 "<baseline>"
bun script/benchmark-compaction-elision.ts ascii 32
bun script/benchmark-compaction-elision.ts unicode 32 "<baseline>"
bun script/benchmark-compaction-elision.ts unicode 32
```

Os arquivos comparados e as amostras individuais estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/compaction-middle-elision/`.
