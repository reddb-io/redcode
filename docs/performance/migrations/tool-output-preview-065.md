# Prévia de resultados grandes de ferramentas

O backend conta as linhas e encontra o fim da prévia com uma varredura do
texto. Os limites padrão são 2.000 linhas e 50 KiB. O serviço continua
gravando o texto íntegro quando precisa abreviar a saída e preserva a
posição dos anexos em relação aos trechos exibidos.

## PoC no Windows

O benchmark chamou o serviço de produção no Bun 1.4.5, com os resultados
sintéticos já em memória. A medição inclui a gravação da saída completa
quando há truncamento. Cada processo fez 30 chamadas de aquecimento com
uma saída curta e uma coleta de lixo antes do lote. O pico de RSS inclui
a inicialização e o aquecimento. A CPU soma o tempo de usuário e sistema.

| Saída | Chamadas por lote | Pico de RSS | CPU por lote | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| ASCII, 7,15 MiB | 4 | 366,35 → 291,34 MiB | 329 → 188 ms | 655,11 → 265,60 ms |
| Unicode, 10,30 MiB | 4 | 373,63 → 347,60 MiB | 109 → 108 ms | 183,46 → 127,20 ms |
| Unicode, 10,30 MiB | 24 | 524,95 → 476,25 MiB | 1.094 → 375 ms | 2.031,92 → 1.441,40 ms |
| Curta, 57 bytes | 32.000 | 266,48 → 252,98 MiB | 93 → 78 ms | 85,85 → 64,81 ms |

As medianas usam cinco processos por versão e cenário nos lotes iniciais.
A diferença de CPU no primeiro lote Unicode ficou dentro da resolução
do contador do Windows, então a medição foi repetida com 24 chamadas e
três processos por versão. A CPU e a duração variaram mais nesse lote.
Os SHA-256 da prévia e do último arquivo gravado em cada amostra coincidiram
entre as versões. Para comparar os avisos, o hash da prévia usa um nome fixo
no lugar do caminho temporário.

## Validação

O teste de regressão cobre a contagem de linhas vazias e CRLF, o limite
em bytes de um trecho Unicode, o posicionamento do anexo e o texto gravado.
O teste de recarga de configuração agora inicializa o limite na instância
usada pelo plugin. Os 13 testes focados passaram, e o teste de configuração
também passou com o algoritmo anterior. O `bun run check` passou, e o
backend usa a varredura por padrão.

## Reprodução

Execute em `packages/core`, substituindo `<baseline>` pelo caminho do
arquivo `tool-output.ts` anterior à mudança.

```sh
bun script/benchmark-tool-output-preview.ts ascii 4 "<baseline>"
bun script/benchmark-tool-output-preview.ts ascii 4
bun script/benchmark-tool-output-preview.ts unicode 24 "<baseline>"
bun script/benchmark-tool-output-preview.ts unicode 24
bun script/benchmark-tool-output-preview.ts short 32000 "<baseline>"
bun script/benchmark-tool-output-preview.ts short 32000
```

As amostras e as duas versões do serviço estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/tool-output-preview/`.
