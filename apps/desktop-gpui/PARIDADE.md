# Paridade do RedCode Desktop Nativo (Rust / GPUI)

> **Referência:** `packages/app` (`754` arquivos) + `packages/session-ui` (`121` arquivos) sobre o daemon `redcode serve --service` (`:35555`).
> **Base GPUI:** `@reddb-io/design-system` `v2026.12.22` (`reddb-io-design-system-gpui`) + `crates/redcode-client`.
> **Regra de ouro:** não marcar `[x]` enquanto o fluxo real contra o daemon não existir, não estiver conectado aos endpoints verdadeiros e não estiver validado.

---

## Resumo de Cobertura Atual

| Domínio | Status atual | O que já funciona | Maior lacuna |
| :--- | :---: | :--- | :--- |
| **1. Shell, Abas & Projetos** | ~35% | Rail `Home/Server/Agents/Settings`, abas horizontais, filtro de sessões, árvore `Projects`/`Recents`, `Ctrl+K`, Light/Dark, `Density`/`MotionLevel` | Persistência de estado (abas/layout/tema), histórico `←`/`→`, reabrir aba fechada (`Ctrl+Shift+T`), arquivar/deletar sessão, seletor nativo de pastas, multi-servidor |
| **2. Sessão, Timeline & Streaming** | ~25% | Histórico paginado, agrupamento de tools em `Worked · ...`, Markdown com `**bold**`/`code`/`CodeBlock`/`ReviewReport`, SSE básico | Streaming incremental real (sem refetch completo/flicker), auto-scroll inteligente + botão "Ir ao fim", filtros de mensagens sintéticas (`Loaded AGENTS.md`), busca na conversa (`Ctrl+F`), `Task Activity Strip` (`todo`), medidor real de contexto (`%`), subagentes inline, fork/revert/export/share |
| **3. Composer & Controles de Turno** | ~15% | Envio simples (`POST /api/session/:id/prompt`), `Ctrl+Enter`, `Esc` para interromper | Seletor real de **Agente**, seletor real de **Modelo + Reasoning Effort**, modo **Auto-approve / Permissão**, **Slash Commands** (`/`), menções **`@arquivo`/`@agente`/`@skill`**, anexos/imagens/drag-drop, fila de prompts (`steer`/`queue`), histórico com `↑`/`↓`, modo `/goal`, voz |
| **4. Docks de Interação (Thread)** | ~55% | `Permission` (`once`/`always`/`reject`), `Checkpoint` (`approve`/`request_changes`/`reject` + nota), `Form` (`string`/`boolean`/`number`/`multiselect`/`external`) | Teclas rápidas `1..9` no Decision Card, evidência/tradeoff completos do `question-decision`, `Plan Approval`, MCP OAuth dock, Vault dock, WebSearch dock, recibos inline na timeline |
| **5. Painel Direito (Review / Files / Terminal / Creator / Design)** | ~20% | `Review` (diff unificado básico), `Terminal` (`/api/shell` one-shot com polling), `Workers`, `ACP` | Comentários inline por linha no diff, árvore de arquivos + preview de código (`/api/fs`), **PTY interativo real** via WebSocket (`/api/pty/:id/connect`), abas de **Creator Components / Plugins** e **Design Mode** |
| **6. Central de Agentes, Tasks & Fleet** | ~20% | Lista de Workers (`local`/`remote`/`tunnel`), gerador de convite reverse-tunnel, lista de Harnesses (`claude`/`codex`/`acp`) | **Agents Inbox** unificada, **Task Graph & Reconciliation** (aprovar/aplicar worktree de subagente), **Usage & Cost Projection**, **Automations** (cron / PR `--watch`), **Worktrees** (inventário/limpeza), **Environments**, gráficos de CPU/RAM e inspeção de batches/tasks |
| **7. Providers, MCP & Settings** | ~10% | Conexão URL/senha, `Discover Local`, `Start Local Daemon`, `Density`/`Motion` | Catálogo & conexão de **Providers** (OAuth/API key/contas), gestão de **Modelos**, gestão de **MCP Servers**, **Keybinds**, **Notifications/Sound**, **Agent Tools**, **Workspaces/LSP**, **Remote Access / Pairing QR** |
| **8. Empacotamento, Auto-update & Testes Visuais** | ~10% | `cargo test` (12 testes unitários), `cargo clippy -D warnings`, binário debug local | Testes headless GPUI (`gpui-kit/test-support`) com screenshots de evidência, instalador Windows/macOS/Linux, protocolo `redcode://`, lifecycle completo do sidecar |

---

## Matriz 1-a-1 de Features (Checklist de Paridade)

### 1. Shell, Janela, Abas e Projetos
- [x] Janela nativa GPUI com `TitleBar` customizada e alternância Light/Dark (`@reddb-io/design-system v2026.12.22`).
- [x] Rail vertical (`Home`, `Server`, `Agents`, `Settings`) + sidebar colapsável (`◧`) + inspetor direito colapsável (`◨`).
- [x] Abas horizontais de sessões na titlebar com seleção, fechamento (`×`) e criação rápida (`+`).
- [x] Sidebar com `Filter sessions`, alternância `By attention | By project`, árvore colapsável `Projects` (`Show more N`) e seção `Recents`.
- [x] Paleta de comandos `Ctrl+K` (`app::CommandPalette`).
- [ ] **Persistência de workspace local**: restaurar abas abertas, última sessão ativa, larguras dos painéis, tema, `Density` e `MotionLevel` ao reabrir.
- [ ] **Histórico de navegação**: botões `←` / `→` no topo e reabrir aba fechada (`Ctrl+Shift+T`).
- [ ] **Gerenciamento de sessões na sidebar**: renomear inline, arquivar (`POST /api/session/:id/archive`), excluir com confirmação (`DELETE /api/session/:id`), badge real de **atenção** (aguardando permissão/form/rodando/não lida).
- [ ] **Gerenciamento de projetos**: abrir pasta via seletor nativo do OS (`cx.prompt_for_paths`), abrir projeto no Explorer/terminal, gerenciar worktrees vinculadas.
- [ ] **Multi-servidor**: lista de servidores salvos (`servers/registry`), troca rápida entre localhost / LAN / VPN, status de saúde em tempo real e emparelhamento por código/QR (`/api/remote-access`).

### 2. Sessão, Timeline e Streaming em Tempo Real
- [x] Projeção editorial sem bordas nas mensagens + resumo colapsável `Worked for … ⌄` para chamadas de ferramentas.
- [x] Markdown com headings, listas, blockquotes, `**negrito**`, `` `code` ``, `CodeBlock` e promoção automática de `ReviewReport` em card nativo.
- [ ] **Streaming incremental real via SSE (`/api/event`)**: aplicar deltas de texto/tool/status em memória (120fps, zero refetch completo por token, zero flicker).
- [ ] **Auto-scroll inteligente + virtualização**: acompanhar o fim enquanto gera, pausar se o usuário subir o scroll, botão flutuante "Voltar ao fim" e paginação de histórico antigo (`cursor`).
- [ ] **Limpeza de ruído na timeline**: ocultar/colapsar mensagens internas (`Loaded AGENTS.md`, lembretes `synthetic` de todo) em indicador discreto em vez de jogar no meio da conversa.
- [ ] **Header real da sessão**: porcentagem real da janela de contexto (`tokens / context_limit`, ex. `26% · $4.54`), indicador de execução ativo (spinner/elapsed), menu de ações (`Fork`, `Revert`, `Export`, `Share`, `Copy ID`).
- [ ] **Task Activity Strip (`GET /api/session/:id/todo`)**: barra colapsável acima do composer (`Task activity · 14 waiting · 75 blocked`) com drawer do grafo de tarefas.
- [ ] **Subagentes & Child Sessions**: cards de subagente na timeline com status ao vivo e clique para abrir a sessão filha em aba.
- [ ] **Outputs & Tool Renderers ricos**: preview de diff inline em `patch`/`edit`, preview de stdout em `shell`, recibos compactos de `decision`/`ask_form`/`checkpoint`, resumo + abrir no browser para `present_view` / MCP Apps.
- [ ] **Busca na conversa (`Ctrl+F`)**, banners de erro/retry com backoff e botão `Wake`/`Resume`.

### 3. Composer Completo
- [x] Campo de prompt conectado a `POST /api/session/:id/prompt` (`Ctrl+Enter`) e interrupção (`Esc`).
- [ ] **Input multiline real**: `Enter` envia (ou `Ctrl+Enter` configurável), `Shift+Enter` quebra linha com crescimento automático de altura.
- [ ] **Seletor real de Agente** (`GET /api/agent` + `POST /api/session/:id/agent`): trocar entre `build`, `plan`, `creator`, `review`, etc. direto no rodapé do composer.
- [ ] **Seletor real de Modelo + Reasoning Effort** (`GET /api/provider` + `POST /api/session/:id/model`): busca de modelos, favoritos/recentes, seletor de esforço (`Low`/`Medium`/`High`).
- [ ] **Controle de Auto-approve / Modo de Permissão** no rodapé do composer.
- [ ] **Slash Commands (`/`)**: popup de autocomplete carregado de `GET /api/command` (`/review`, `/compact`, `/goal`, comandos de skills/plugins) + execução via `POST /api/session/:id/command`.
- [ ] **Menções `@`**: autocomplete de arquivos do projeto, agentes e skills (`files`, `agents`, `skills` no `PromptInput`).
- [ ] **Anexos & Imagens**: botão `+` para anexar arquivos/imagens, colar imagem do clipboard e drag-and-drop na janela.
- [ ] **Fila de prompts & Steering**: enfileirar mensagens ou fazer `steer` enquanto o agente está rodando + painel de fila editável (`GET /api/session/:id/inbox`).
- [ ] **Histórico de prompts** (`↑` / `↓` no composer) + **Diálogo `/goal`** (iniciar/pausar/retomar/cancelar objetivo autônomo).

### 4. Docks de Interação Humana (Thread)
- [x] Dock de **Permission** (`Approve once`, `Always allow`, `Deny`).
- [x] Dock de **Checkpoint** (`summary`, `checklist`, `files`, nota opcional, `Approve` / `Request changes` / `Reject`).
- [x] Dock interativo de **`ask_form` / `question`** (`string`, `boolean`, `number`, `integer`, `multiselect`, `external`, validação e `Cancel`).
- [ ] **Decision Card completo**: renderizar `description`, `tradeoff`, `evidence` de cada opção + atalhos de teclado `1..9` + suporte a condições `when` entre campos.
- [ ] **Docks especializados**: `Plan Approval`, `MCP OAuth / Elicitation`, `Vault / Credenciais` e `WebSearch`.

### 5. Painel Direito (Workbench / Inspector)
- [x] Aba **Review** exibindo diffs unificados da sessão (`GET /api/session/:id/diff`).
- [x] Aba **Terminal** executando comandos via `/api/shell` com saída incremental e `Kill`.
- [ ] **Review avançado**: árvore de arquivos modificados, filtro por arquivo, expandir/colapsar hunks, **comentários inline por linha** (que vão direto como contexto para o composer!) e revert por arquivo.
- [ ] **Terminal PTY Interativo real**: conectar via WebSocket autenticado (`POST /api/pty/:id/connect-token` → `WS /api/pty/:id/connect`) com múltiplas abas de terminal, stdin interativo, resize e persistência de PTY.
- [ ] **Explorador de Arquivos (`/api/fs`)**: navegar na árvore do projeto e abrir arquivos em abas de leitura com highlight.
- [ ] **Creator Components & Plugins**: listar componentes/plugins instalados no projeto (`/api/creator-component`, `/api/creator-plugin`), instalar/atualizar e abrir preview.
- [ ] **Design Mode**: listar sessões/revisões/feedback de Design (`/api/experimental/session/:id/design`) e abrir o preview interativo no browser/WebView do OS.

### 6. Central de Agentes, Tasks, Workers e Automations
- [x] Lista de Workers (`local`, `remote`, `tunnel`), status online/latência e gerador de convite Reverse-Tunnel K8s/NAT.
- [x] Lista de Harnesses (`claude`, `codex`, `acp`) e execuções ativas.
- [ ] **Agents Inbox**: caixa unificada de todas as sessões aguardando permissão, decisão, checkpoint ou revisão.
- [ ] **Task Graph & Reconciliation**: visualizar tasks/subagentes, inspecionar diff da worktree da task e preparar/aplicar integração (`prepareIntegration` / `applyIntegration`).
- [ ] **Usage & Cost Dashboard**: gráficos nativos (`Data` kit: `BarChart`, `MetricStrip`, `KpiCard`) de custo/tokens por dia e por modelo (`GET /api/experimental/session/stats`).
- [ ] **Automations**: criar/editar/ativar/pausar/executar automações recorrentes (incluindo PR `--watch`) e inspecionar histórico de runs (`GET/POST /api/automation`).
- [ ] **Worktrees**: inventário completo, criação, limpeza e troca de worktree por sessão (`GET /api/worktree`).
- [ ] **Worker Pool avançado**: adicionar/remover workers locais e remotos, submeter batches concorrentes pela UI, inspecionar tarefas de um batch, monitorar CPU/memória de hosts (`/api/workers/:id/resources`).
- [ ] **Harnesses avançado**: configurar argumentos/instâncias `acp`/`claude`/`codex`, rodar `probe`, fluxo de login e controle de runs (`interrupt`/`resume`/`fork`/`close`).

### 7. Providers, MCP e Settings Completos
- [x] Tela de conexão (URL/senha, `Discover Local`, `Start Local Daemon`) + `Density` e `MotionLevel`.
- [ ] **Providers & Contas**: listar providers disponíveis, conectar via API Key ou OAuth, remover contas e gerenciar catálogo de modelos.
- [ ] **MCP Servers**: listar servidores configurados, status conectado/erro, reconectar, inspecionar tools e adicionar novo servidor MCP.
- [ ] **Settings completos**: Geral, Aparência (persistida), Modelos & Reasoning padrão, Keybinds, Notificações/Sons, Environments de projeto/worker, Experimental, Sobre/Licenças.

### 8. Qualidade, Evidências e Distribuição
- [x] Testes unitários Rust (`cargo test --workspace --offline`) e lint rigoroso (`cargo clippy -- -D warnings`).
- [ ] **Suíte de verificação visual/headless GPUI** (`gpui-kit/test-support`): abrir fluxos reais contra um daemon de teste, validar estado e salvar evidências (mesmo padrão de `red-ui/apps/desktop-gpui`).
- [ ] **Sidecar lifecycle & empacotamento**: build `--release` com ícone da marca, gerenciamento limpo do processo `redcode serve --service`, protocolo `redcode://` e instalador.

---

## Plano de Ataque em 8 Milestones (Ordem por Impacto Diário)

> Após **M1 + M2 + M3**, o GPUI já substitui o uso diário principal de chat/código/review/terminal. **M4 → M8** fecham o restante da plataforma até permitir aposentar o Electron.

1. **M1 — Núcleo Real de Sessão & Composer (Daily Driver Base)**
   - Streaming SSE incremental real (sem refetch completo) + auto-scroll inteligente + filtragem de mensagens `synthetic`/`AGENTS.md`.
   - Seletor real de **Agente** + **Modelo / Reasoning Effort** + **Auto-approve** no composer + input multiline.
   - Header real com **% de contexto + custo** + **Task Activity Strip** (`GET /api/session/:id/todo`).
   - Ações de sessão na sidebar/header: renomear, arquivar, deletar, fork, abrir pasta via OS picker, persistência de abas/tema/densidade.
2. **M2 — Power Composer (`/`, `@`, Anexos, Fila/Steering, Histórico)**
   - Autocomplete de **Slash Commands (`/`)** e menções **`@arquivo`/`@agente`/`@skill`**.
   - Anexos/imagens (picker + clipboard), fila de prompts (`steer`/`queue`), histórico (`↑`/`↓`) e `/goal`.
3. **M3 — Workbench Direito Real (Review com Line Comments + PTY Interativo + Files)**
   - **PTY WebSocket real** (`/api/pty/:id/connect` com múltiplas abas interativas via `tokio-tungstenite`).
   - **Review** com árvore de arquivos, hunks e comentários por linha enviados ao composer.
   - **Explorador de Arquivos** (`/api/fs`) com preview de código.
4. **M4 — Docks Completos & Subagentes/Outputs na Timeline**
   - Decision Card completo (`tradeoff`/`evidence`, atalhos `1..9`, campos condicionais `when`), `Plan Approval`, MCP/Vault/WebSearch docks.
   - Cards de subagentes com drilldown para sessão filha, inline diffs/shell previews e recibos de decisão.
5. **M5 — Central de Agentes (`Inbox`, `Tasks/Reconciliation`, `Automations`, `Worktrees`, `Usage`)**
   - Todas as telas da navegação `Agents` com gráficos nativos (`Data` kit) de custo/tokens e reconciliação de worktrees.
6. **M6 — Fleet Completo (`Workers`, `Batches`, `Resources`, `Harnesses ACP/Claude/Codex`)**
   - Gestão completa de workers locais/remotos/túneis, disparo e inspeção de batches, telemetria de host e gestão/login de harnesses.
7. **M7 — Providers, MCP, Multi-Servidor, Creator/Design & Settings Completos**
   - Fluxos completos de conexão de Providers/MCP, registro multi-servidor + pairing, abas de Creator/Design e todas as seções de Settings.
8. **M8 — Testes Headless GPUI (`test-support`), Empacotamento & Aposentadoria do Electron**
   - Suíte automatizada de paridade visual/funcional contra daemon real, build release assinado, ícone e instalador.
