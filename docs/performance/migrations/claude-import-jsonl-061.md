# Leitura do JSONL na importação de sessões do Claude Code

O importador lê cada arquivo em um buffer de bytes. Acima de 256 KiB,
delimita as linhas no buffer e decodifica um registro por vez. Dos metadados
brutos de ferramentas, o importador conserva o identificador necessário
para vincular subagentes. Arquivos de até 256 KiB são decodificados de uma vez.

## PoC no Windows

O benchmark chamou o adaptador real de importação no Bun 1.4.5. Mediu a
leitura, a decodificação e a normalização da sessão. Cada processo fez
uma importação de aquecimento, seguida de coleta de lixo e do lote
medido. O pico de RSS inclui a inicialização do processo e o aquecimento.
A CPU soma tempo de usuário e sistema.

| Arquivo sintético | Importações por lote | Pico de RSS | CPU por lote | Tempo por lote |
| --- | ---: | ---: | ---: | ---: |
| 32,30 MiB, com logs de 48 chamadas de ferramenta | 4 | 533,48 → 361,98 MiB | 281,00 → 257,50 ms | 453,03 → 387,99 ms |
| 6,41 KiB, com quatro chamadas de ferramenta | 500 | 110,79 → 111,32 MiB | 108 → 94 ms | 527,03 → 548,10 ms |

As medianas usam dez processos por versão no cenário grande e cinco
no cenário pequeno, com versões intercaladas. O cenário grande agrega
duas rodadas nas quais o caminho para arquivos maiores era o mesmo.
No controle pequeno, o aumento mediano de duração equivale a 0,04 ms
por importação. Todas as amostras de cada cenário produziram o mesmo
SHA-256 da sessão normalizada, incluindo os avisos.

## Validação

O teste de regressão cobre BOM UTF-8, Unicode, linhas vazias e inválidas,
CRLF e o último registro sem quebra de linha. A comparação inclui a sessão
principal, o vínculo ao subagente e os avisos de ambos. Passaram os 22
testes aplicáveis no Windows e o `bun run check`. A leitura otimizada
é o padrão do importador para arquivos acima de 256 KiB.

## Reprodução

Execute em `packages/core`. Substitua `<lab>` pelo diretório para as
entradas e `<baseline>` pelo arquivo anterior à mudança.

```sh
bun script/benchmark-claude-import-jsonl.ts prepare large "<lab>"
bun script/benchmark-claude-import-jsonl.ts prepare small "<lab>"
bun script/benchmark-claude-import-jsonl.ts measure large "<lab>" 4 "<baseline>"
bun script/benchmark-claude-import-jsonl.ts measure large "<lab>" 4
bun script/benchmark-claude-import-jsonl.ts measure small "<lab>" 500 "<baseline>"
bun script/benchmark-claude-import-jsonl.ts measure small "<lab>" 500
```

As amostras `final-large-*.json` e `bounded-*.json`, as entradas e as
versões comparadas estão em
`C:/Users/filip/artifacts/redcode-rust-study-2026-11-13/claude-import-jsonl/`.
