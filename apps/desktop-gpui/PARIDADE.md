# Paridade do RedCode Desktop Nativo (Rust / GPUI)

> **Referência auditada (código real do repo):**
> - `packages/app` (`754` arquivos)
> - `packages/session-ui` (`121` arquivos)
> - `packages/gui-extensions` (**18 extensões built-in** da coluna direita e plataforma)
> - `packages/app/src/settings/pages.ts` (**16 páginas de Settings**)
> - `packages/app/src/shell/navigation/agents-menu-model.ts` (**12 views da Central `Agents`**)
>
> **Base GPUI:** `@reddb-io/design-system` `v2026.12.22` (`reddb-io-design-system-gpui`, 231 componentes nativos) + `crates/redcode-client`.
> **Regra de ouro:** não marcar `[x]` enquanto o fluxo real contra o daemon não existir, não usar os componentes/tokens oficiais do Design System e não estiver validado.

---

## 0. Contrato Estrito do Design System GPUI (Obrigatório em TODAS as Telas)

> **Status do DS:** M0 concluído — `apps/desktop-gpui/src/` está com **zero** `rgb(0x...)`/`rgba(...)` hardcoded e shell migrado para `ApplicationWorkspace` + `SidebarRail` + `SidebarPanel` + `WorkspaceTabs` + `SplitView` + `Toolbar` + `Tabs` do `reddb-io-design-system-gpui`.

- [x] **Zero cores hardcoded (`rgb(0x...)`)**: toda superfície, texto, borda, hover, seleção e feedback vem exclusivamente de `Appearance::palette()`, `Appearance::workspace_colors()` e `Appearance::button()`/`Appearance::field()`.
- [x] **Tokens espaciais e de tema**: `Appearance::spatial()`, `Appearance::radius()`, `Appearance::panel_radius()` aplicados no shell com persistência real de `Density` (`Tiny | Compact | Comfortable | Spacious`), `Scheme` (`Light | Dark`) e `MotionLevel` (`Calm | Tactile | Expressive | Playful`).
- [~] **Componentes canônicos do `reddb-io-design-system-gpui` obrigatórios**:
  - [x] Shell & Layout: `app::ApplicationWorkspace`, `app::SidebarRail` / `SidebarRailItem`, `app::SidebarPanel`, `app::WorkspaceTabs` / `WorkspaceTab`, `app::SplitView`, `app::Toolbar` / `ToolbarItem`, `app::CommandPalette`.
  - [~] Controles & Forms: `base::{Button, Tabs, Card, Badge, Alert, EmptyState, Text, Heading, Eyebrow}` em uso; `Select`/`Combobox`/`Switch`/`Dialog`/`DropdownMenu`/`ScrollArea`/`CodeBlock`/`Kbd` entram em M1–M7.
  - [~] Dados & Agentes: `app::{ApprovalPrompt, Diff, PropertyPanel}` + `data::TerminalSession` em uso; `ChangeReview`, `TaskList`, `UsageMeter`, `DataTable`, `TreeView`, `JsonTree`, `BarChart`, `KpiCard`, `EventLog`, `TraceWaterfall`, `WorkflowDiagram` entram em M1–M6.

---

## 1. Shell, Janela, Abas e Projetos (`packages/app/src/shell`, `home`)
- [x] Janela nativa GPUI com `TitleBar`, `ApplicationWorkspace`, `SidebarRail`, `SidebarPanel`, `WorkspaceTabs`, `SplitView` e `Toolbar` oficiais do DS.
- [x] Paleta de comandos `Ctrl+K` (`app::CommandPalette`).
- [x] **Persistência de workspace local**: restaurar abas abertas, última sessão, larguras da sidebar e do `SplitView` do inspector, aba ativa do inspector, `Scheme`, `Density` e `MotionLevel` (`~/.red/code/desktop-gpui.json`).
- [x] **Histórico de navegação**: botões `←` / `→` na titlebar e reabrir aba fechada (`Ctrl+Shift+T`).
- [x] **Ações de sessão na sidebar e header**: renomear inline (`PATCH /api/session/:id`), arquivar (`POST /api/session/:id/archive`), excluir (`DELETE /api/session/:id`), fork (`POST /api/session/:id/fork`), copiar ID e indicadores reais de atenção (`Running` / `Needs input` em `By attention` e `By project`).
- [~] **Projetos & Workspaces**: abrir pasta via seletor nativo (`cx.prompt_for_paths`) implementado; falta abrir no Explorer/editor e trocar/criar worktree.
- [ ] **Multi-servidor (`servers/registry`, `servers/connect`)**: cadastro de múltiplos servidores (local, LAN, VPN, HTTPS), health-check contínuo, troca rápida e emparelhamento por código/QR.

## 2. Sessão, Timeline e Streaming (`packages/app/src/session`, `packages/session-ui`)
- [x] Projeção editorial com resumo colapsável `Worked for … ⌄` + Markdown (`**bold**`, `` `code` ``, `CodeBlock`, `ReviewReport`).
- [x] **Streaming SSE incremental real (`/api/event`)**: deltas de texto/reasoning/tool/usage/status aplicados em memória via `apply_sse_event` (zero refetch completo por token).
- [~] **Auto-scroll inteligente + paginação**: `ScrollHandle` com sticky auto-scroll e botão `↓ Jump to latest` implementados; falta paginação de mensagens antigas via `cursor`.
- [x] **Filtro de ruído interno**: mensagens `Synthetic`, `Loaded …AGENTS.md` e lembretes de todo ocultos por padrão fora do fluxo editorial, com toggle `Show/Hide Internal Notices` persistido.
- [~] **Header real da sessão**: `%` da janela de contexto + custo real (`26% ctx · $4.54`), indicador vivo `Running`/`Waiting approval` e menu DS (`Rename`, `Fork`, `Archive`, `Copy ID`, `Delete`) implementados; falta `Revert`, `Export` e `Share`.
- [x] **Task Activity Strip (`GET /api/session/:id/todo`)**: barra colapsável acima do composer (`Task activity · active · waiting · blocked · done`) com lista expansível das tasks.
- [ ] **Subagentes & Child Sessions**: cards de subagente na timeline com status ao vivo e abertura da sessão filha em nova aba.
- [ ] **Tool Renderers & Outputs ricos**: diff inline em `patch`/`edit`, saída resumida de `shell`, recibos de decisão/form/checkpoint, resumo + abrir externo para `present_view` / MCP Apps.
- [ ] **Busca na conversa (`Ctrl+F`)** e banners de erro/retry com `Wake`/`Resume`.

## 3. Composer Completo (`packages/app/src/composer`, `session/composer`)
- [x] **Editor multiline real** (`Textarea` + `TextareaState::auto_grow(2, 8)` com soft-wrap, `Ctrl+Enter` para enviar, `Esc` para interromper).
- [x] **Seletor real de Agente** (`GET /api/agent`, `POST /api/session/:id/agent`) com `DropdownMenu` do DS.
- [x] **Seletor real de Modelo + Reasoning Effort** (`GET /api/model`, `POST /api/session/:id/model`, variantes `reasoningVariantIDs`) com `DropdownMenu` do DS.
- [x] **Controle de Auto-approve / Permissão** (`Ask` / `Auto-approve`) persistido no rodapé do composer com auto-aprovação ao vivo de `permission.asked` e sweep de pendências.
- [ ] **Slash Commands (`/`)**: autocomplete de `GET /api/command` e execução via `POST /api/session/:id/command`.
- [ ] **Menções `@`**: autocomplete de arquivos do projeto, agentes e skills (`PromptInput.files/agents/skills`).
- [ ] **Anexos & Imagens**: seletor de arquivos, colar imagem do clipboard e drag-and-drop.
- [ ] **Fila de prompts & Steering** (`delivery: "steer" | "queue"`, painel de fila via `/api/session/:id/inbox`).
- [ ] **Histórico de prompts (`↑`/`↓`)**, **Diálogo `/goal`** e **Voice input**.

## 4. Docks de Interação Humana (`packages/app/src/session/requests`)
- [x] `Permission` (`Approve once`, `Always allow`, `Deny`).
- [x] `Checkpoint` (`summary`, `checklist`, `files`, nota opcional, `Approve` / `Request changes` / `Reject`).
- [x] `ask_form` / `question` (`string`, `boolean`, `number`, `integer`, `multiselect`, `external`, validação e `Cancel`).
- [ ] **Decision Card completo**: `description`, `tradeoff`, `evidence`, atalhos `1..9`, condições `when` entre campos.
- [ ] **Docks especializados**: `Plan Approval`, `MCP OAuth / Elicitation`, `Vault / Credenciais`, `WebSearch`.

## 5. Coluna da Direita — Todas as 18 GUI Extensions (`packages/gui-extensions/src/renderer.ts`)

| # | Extensão | Papel no RedCode | Estratégia GPUI | Status |
| :-: | :--- | :--- | :--- | :-: |
| 1 | `review` | Diff por arquivo, hunks, **line comments** para o composer, revert | Nativo GPUI (`Diff`, `ChangeReview`, `TreeView`) | `[~]` (só diff básico) |
| 2 | `terminal` | Terminal **PTY interativo multi-aba** (`WS /api/pty/:id/connect`) | Nativo GPUI (`tokio-tungstenite` + `TerminalSession` / terminal grid) | `[~]` (só `/api/shell` one-shot) |
| 3 | `file` | Árvore de arquivos do projeto + viewer + busca (`/api/fs`) | Nativo GPUI (`TreeView` + `CodeBlock` / `Editor`) | `[ ]` |
| 4 | `context` | Breakdown da janela de contexto (tokens por sistema/tools/arquivos/mensagens) | Nativo GPUI (`BreakdownBar`, `UsageMeter`, `DataTable`) | `[ ]` |
| 5 | `execution` | Grafo de execução, subagentes vivos e monitors (`/execution-graph`, `/monitor`) | Nativo GPUI (`WorkflowDiagram`, `TraceWaterfall`, `TaskList`) | `[ ]` |
| 6 | `delivery` | Entrega Git / PR / integração de worktree | Nativo GPUI (`Card`, `ChangeReview`, `Steps`) | `[ ]` |
| 7 | `details` | Metadados da sessão, artefatos publicados (`/artifact`), custos | Nativo GPUI (`PropertyPanel`, `DataTable`) | `[ ]` |
| 8 | `btw` | Scratchpad de pergunta paralela `/btw` | Nativo GPUI (`ChatMessage` + `InputState`) | `[ ]` |
| 9 | `debug` | Event log SSE, chamadas HTTP/RPC e inspetor JSON | Nativo GPUI (`EventLog`, `JsonTree`, `DataTable`) | `[ ]` |
| 10 | `creator` | Abas **Visual** e **Plugins** (Creator Components & Plugins do projeto) | Lista/gestão nativa + preview web sob demanda | `[ ]` |
| 11 | `design` | Design Mode (sessões, revisões, feedback, whiteboard) | Revisões/feedback nativos + abrir preview no browser/WebView | `[ ]` |
| 12 | `browser` | Automação / inspeção de browser | Status/controles nativos + janela browser do OS | `[ ]` |
| 13 | `pairing` | Emparelhamento remoto / QR Code (`/api/remote-access`) | Nativo GPUI (`Dialog`, código + link) | `[ ]` |
| 14 | `import` | Importar sessões estrangeiras (Claude Code, Codex, Cursor) | Nativo GPUI (`Dialog` + `/api/experimental/session/import`) | `[ ]` |
| 15 | `ssh` | Túneis e hosts remotos via SSH | Nativo GPUI | `[ ]` |
| 16 | `wsl` | Integração Windows WSL (descoberta de distros e caminhos) | Nativo GPUI (Windows) | `[ ]` |
| 17 | `updater` | Verificação e aplicação de atualização do desktop | Nativo GPUI | `[ ]` |
| 18 | `microsoft-office` | Visualização/integração de documentos Office | Abrir via OS / fallback WebView | `[ ]` |

## 6. Central `Agents` — Todas as 12 Views (`agents-menu-model.ts`)

### Execution (6)
- [ ] `sessions` — Visão de frota de sessões com filtros, busca e ações rápidas (`steer`/`queue`).
- [ ] `tasks` — Grafo de tasks, revisão de diff de worktree e integração (`prepareIntegration` / `applyIntegration`).
- [ ] `automations` — CRUD de automações recorrentes (incl. PR `--watch`), histórico de runs, pausar/executar.
- [ ] `inbox` — Caixa unificada de todas as permissões, perguntas e checkpoints pendentes entre sessões.
- [~] `harness` — Lista de `claude`/`codex`/`acp` (falta: configurar argumentos/instâncias, `probe`, fluxo de login e controle de runs).
- [ ] `usage` — Dashboard de uso e projeção de custos com gráficos nativos (`BarChart`, `KpiCard`, `MetricStrip` via `/api/experimental/session/stats`).

### Workspaces (3)
- [ ] `project-environments` — Variáveis de ambiente por projeto.
- [ ] `environments` — Ambientes configuráveis para execução/workers.
- [ ] `worktrees` — Inventário, criação, limpeza e troca de worktrees Git.

### Infrastructure (3)
- [~] `servers` — Lista de Workers e convite Reverse-Tunnel K8s (falta: adicionar/remover workers, disparar/inspecionar batches e tarefas).
- [ ] `hosts` — Histórico de CPU/RAM de hosts e workers (`/api/resources`, `/api/workers/:id/resources`).
- [ ] `memory` — Capturas diagnósticas de memória do servidor/desktop (`/api/memory/captures`).

## 7. Settings — Todas as 16 Páginas (`packages/app/src/settings/pages.ts`)

- [ ] **1. `general` (Preferences)** — Comportamento geral, idioma, envio `Enter`/`Ctrl+Enter`, auto-update.
- [~] **2. `appearance`** — Tema Light/Dark, `Density`, `MotionLevel` (falta: persistir preferências + controle de `timeline-detail`).
- [ ] **3. `voice`** — Entrada de voz / transcrição.
- [ ] **4. `notifications`** — Alertas nativos do OS e sons ao terminar/pedir aprovação.
- [ ] **5. `shortcuts` (Keybinds)** — Visualizar e customizar atalhos de teclado.
- [ ] **6. `projects`** — Lista de projetos, opções, ações e status de LSP por projeto.
- [ ] **7. `workspaces`** — Estratégias e regras de worktrees/workspaces.
- [ ] **8. `providers`** — Conectar/desconectar providers (API key / OAuth / contas múltiplas).
- [ ] **9. `models`** — Catálogo de modelos, habilitar/ocultar, modelo padrão e reasoning effort padrão.
- [ ] **10. `reporting`** — Configuração de usage reporting.
- [ ] **11. `agent-tools`** — Políticas e permissões salvas de ferramentas (`/api/permission/saved`).
- [ ] **12. `extensions`** — Servidores **MCP** (listar, conectar, reconectar, tools, adicionar/remover) e extensões de agente.
- [~] **13. `servers`** — URL/senha, `Discover Local`, `Start Local Daemon` (falta: inventário multi-servidor e Remote Access / Pairing).
- [ ] **14. `experimental`** — Flags experimentais do servidor/cliente.
- [ ] **15. `gui-extensions`** — Habilitar/desabilitar extensões de painel e modo dev.
- [ ] **16. `about`** — Versão, licenças de crates/fontes e informações do sistema (`/api/system`).

## 8. Qualidade, Evidências e Distribuição
- [x] Testes unitários Rust (`cargo test --workspace --offline`) + `cargo clippy -- -D warnings`.
- [ ] **Suíte headless GPUI (`gpui-kit/test-support`)** com evidências visuais contra daemon real (mesmo padrão do `red-ui`).
- [ ] **Build release, ícone, protocolo `redcode://` e instalador**.

---

## Plano de Ataque Revisado (9 Milestones)

- [x] **M0 — Migração Estrita para o Design System GPUI (Fundação Limpa):** remover 100% dos `rgb(0x...)` hardcoded e `div()` manuais; adotar `ApplicationWorkspace`, `SidebarRail`, `SidebarPanel`, `WorkspaceTabs`, `SplitView`, `Toolbar` e tokens `Appearance::palette()/spatial()` de verdade + persistência de layout/preferências.
- [x] **M1 — Núcleo Real de Sessão & Composer:** SSE incremental real (sem refetch), auto-scroll, filtro de `synthetic`/`AGENTS.md`, seletores DS reais de **Agente**, **Modelo + Reasoning** e **Auto-approve**, multiline, **% de contexto**, **Task Activity Strip**, ações de sessão (`archive`/`delete`/`rename`/`fork`, folder picker).
- **M2 — Power Composer:** autocomplete `/` e `@`, anexos/imagens, fila (`steer`/`queue`), histórico `↑`/`↓`, `/goal`.
- **M3 — Coluna Direita Core (`review`, `terminal`, `file`, `context`, `details`):** PTY WebSocket interativo multi-aba, diff com line comments para o composer, explorador de arquivos `/api/fs`, breakdown de contexto e artefatos.
- **M4 — Coluna Direita Avançada (`execution`, `delivery`, `btw`, `debug`, `creator`, `design`, `import`, `pairing`):** grafo de execução/monitors, entrega Git/PR, `/btw`, event log/JSON debug, Creator Components/Plugins, Design revisões + preview externo, importação e pairing.
- **M5 — Docks Completos & Subagentes na Timeline:** Decision Card completo (`1..9`, `tradeoff`, `evidence`, `when`), `Plan Approval`, MCP/Vault/WebSearch docks, drilldown de subagentes e previews inline.
- **M6 — Central `Agents` (todas as 12 views):** `sessions`, `tasks` (reconciliação), `automations`, `inbox`, `harness` completo, `usage` (gráficos), `project-environments`, `environments`, `worktrees`, `servers` (batches), `hosts` (CPU/RAM), `memory`.
- **M7 — Settings Completos (todas as 16 páginas) + Multi-Servidor + Providers & MCP:** Shell de Settings com busca e navegação lateral cobrindo as 16 seções.
- **M8 — Suíte Headless GPUI (`test-support`), `ssh`/`wsl`/`updater` & Empacotamento Release:** paridade verificada com evidências visuais e instalador para aposentar o Electron.
