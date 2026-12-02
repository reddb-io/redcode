# Recepção de eventos fragmentados no cliente do RedCode

O cliente Promise que alimenta a interface compartilha uma conexão SSE com o servidor. O código anterior juntava o texto pendente ao fragmento recebido e percorria o resultado inteiro para normalizar as quebras de linha e procurar o fim de cada evento. A PoC procura delimitadores apenas no novo trecho decodificado, guardando no máximo duas quebras de linha que ainda podem fazer parte do delimitador seguinte. O conteúdo incompleto continua disponível até a leitura de um evento inteiro. A geração do cliente é feita por `packages/httpapi-codegen`.

## Comparação no Windows

Cada amostra usa um renderer novo do Electron, um perfil descartável, 256 eventos curtos de aquecimento e uma coleta de lixo antes da medição. O benchmark chama o método público `event.subscribe()`, confere o conteúdo integral, o número de eventos e seus IDs. Nos casos com fragmentação controlada também exige um callback de atividade por leitura. São dez pares por carga, com a ordem das versões alternada.

| Carga | Dados entregues |
| --- | --- |
| Pequena | 16.384 eventos, 96 bytes de conteúdo cada, uma leitura por evento |
| Média | Oito eventos de 1 MiB, com leituras de até 64 KiB |
| Grande | Um evento de 12 MiB, com leituras de até 64 KiB, equivalente à carga pesada de um teste do cliente |
| HTTP local | Um evento de 12 MiB enviado em uma resposta HTTP real, com as leituras determinadas pelo Chromium |

O pico de RAM é o maior conjunto de trabalho do processo do renderer desde sua criação, medido pelo Windows. Inclui a preparação da amostra. O tempo decorre entre o início da assinatura e o consumo do último evento, incluindo as verificações de conteúdo. A CPU soma os tempos de usuário e kernel do próprio renderer nesse intervalo, lidos por `process.cpuUsage()` através de um preload exclusivo do teste. Uma série exploratória com `app.getAppMetrics()` para CPU foi descartada porque o contador chegou a recuar. Servidor de teste, GPU e processo principal ficam fora das métricas de CPU e RAM. O caso HTTP inclui o transporte pelo loopback no tempo de entrega, com a resposta enviada em HTTP/1.1 chunked. Todos os dados da carga são sintéticos.

## Resultados no Electron 44.4.5

O renderer do Chromium 152.0.7977.130 foi executado no Windows 11 x64. O código anterior que lê os eventos era idêntico ao da versão 0.92.2. As medianas abaixo comparam dez processos por versão em cada carga. Os números de memória descrevem o pico do renderer durante a jornada.

| Carga | Pico anterior → novo | Tempo anterior → novo |
| --- | ---: | ---: |
| 16.384 eventos pequenos | 93,0 → 92,6 MiB | 131,8 → 114,4 ms |
| Oito eventos de 1 MiB em fragmentos de 64 KiB | 114,5 → 89,5 MiB | 50,2 → 14,4 ms |
| Um evento de 12 MiB em fragmentos de 64 KiB | 355,1 → 156,8 MiB | 984,6 → 18,6 ms |
| Um evento de 12 MiB por HTTP local | 191,8 → 127,1 MiB | 159,1 → 87,2 ms |

No caso HTTP, o pico caiu nos dez pares. A redução pareada variou de 35,1 a 69,5 MiB, com mediana de 63,5 MiB. O evento chegou mais rápido em sete pares. Nos extremos, a entrega foi 148,3 ms mais rápida ou 131,8 ms mais lenta. As duas versões receberam o mesmo conteúdo por HTTP e o Chromium agrupou as leituras de maneira diferente. Com fragmentos fixos de 64 KiB, as dez comparações de cada cenário grande favoreceram a nova implementação tanto em pico de RAM quanto em tempo.

### CPU em lotes

Algumas leituras individuais do caminho novo caíram abaixo da resolução do contador de CPU do Windows. Em uma segunda série, cada processo consumiu oito assinaturas consecutivas da mesma carga. A tabela divide o tempo de CPU do lote por oito e apresenta a mediana de quatro pares de processos. O intervalo inclui a abertura das assinaturas e a drenagem até seu fim.

| Carga por assinatura | CPU anterior | CPU nova |
| --- | ---: | ---: |
| 16.384 eventos pequenos | 69,4 ms | 78,1 ms |
| Oito eventos de 1 MiB em fragmentos de 64 KiB | 17,6 ms | 3,9 ms |
| Um evento de 12 MiB em fragmentos de 64 KiB | 607,4 ms | 8,8 ms |
| Um evento de 12 MiB por HTTP local | 76,1 ms | 3,9 ms |

Nos lotes de eventos pequenos, o aumento entre as medianas foi de 8,7 ms de CPU por assinatura, cerca de 0,53 µs por evento. No caso HTTP, a CPU e o tempo total do lote caíram nos quatro pares.

## Decisão e validação

A leitura incremental passou a ser o caminho padrão no gerador e no cliente gerado do clone local. As duas suítes completas passaram, com 243 testes no cliente e 97 no gerador. A validação incluiu quebras de linha e caracteres UTF-8 divididos entre leituras, comentários de heartbeat, metadados, último evento sem linha em branco e rejeição de um evento fragmentado acima do limite. Outros 400 fluxos reproduzíveis com fragmentação variada retornaram os mesmos eventos, metadados e erros nas duas implementações. O `bun run check` concluiu os 27 trabalhos de verificação de tipos e a etapa de lint. O bundle regenerado usado na verificação final foi idêntico ao medido.

A PoC usa um renderer dedicado à medição, com o sandbox desse renderer de teste desativado para expor o contador de CPU pelo preload. O perfil e as configurações do aplicativo distribuído são independentes do benchmark.

## Reprodução

Gere um bundle antes e outro depois da alteração com o mesmo comando, a partir da raiz do clone. O bundle expõe a implementação pública usada pela interface.

```powershell
bun build packages/client/src/promise/client.ts --target browser --format esm --outfile C:/temp/baseline.mjs
# Depois da mudança no gerador
Push-Location packages/client
bun run generate
Pop-Location
bun build packages/client/src/promise/client.ts --target browser --format esm --outfile C:/temp/candidate.mjs
Push-Location packages/desktop
$electron = bun -e 'console.log(require("electron"))'
Pop-Location
python experiments/fragmented-client-events/run.py --electron $electron --baseline C:/temp/baseline.mjs --candidate C:/temp/candidate.mjs --output C:/temp/sse-results.json
```

Para reproduzir a medição de CPU, use o mesmo comando Python com `--rounds 4 --repeats 8` e um arquivo de saída diferente. O modo de uma assinatura usa dez rodadas por padrão.

[Resultados individuais de RAM e tempo](results/windows-electron.json) · [Medições de CPU em lotes](results/windows-cpu-batches.json)
