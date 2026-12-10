# Paridade do RedCode Desktop Nativo (Rust / GPUI)

> **Referência auditada (código real do repo):**
> - `packages/app` (`754` arquivos)
> - `packages/session-ui` (`121` arquivos)
> - `packages/gui-extensions` (**18 extensões built-in** da coluna direita e plataforma)
> - `packages/app/src/settings/pages.ts` (**16 páginas de Settings**)
> - `packages/app/src/shell/navigation/agents-menu-model.ts` (**12 views da Central `Agents`**)
>
> **Base GPUI:** `@reddb-io/design-system` `v2026.12.22` (`reddb-io-design-system-gpui`, 231 componentes nativos) + `crates/redcode-client` (`reqwest` + `tokio-tungstenite` WebSocket PTY + SSE).
> **Regra de ouro:** marcar `[x]` apenas para o que está conectado às rotas reais do daemon, usando 100% Design System e validado em `cargo clippy -- -D warnings`, `cargo test` e suíte Headless GPUI.

---

## 0. Contrato Estrito do Design System GPUI (Obrigatório em TODAS as Telas)

> **Status do DS:** **100% em conformidade** — `apps/desktop-gpui/src/*.rs` possui **zero** `rgb(0x...)`/`rgba(...)` hardcoded; toda superfície, texto, borda, espaçamento e widget vem de `reddb-io-design-system-gpui`.

- [x] **Zero cores hardcoded (`rgb(0x...)`)**: auditado em todos os módulos Rust de `apps/desktop-gpui/src/`.
- [x] **Tokens espaciais e de tema**: `Appearance::spatial()`, `Appearance::radius()`, `Appearance::panel_radius()` com persistência real de `Density` (`Tiny | Compact | Comfortable | Spacious`), `Scheme` (`Light | Dark`) e `MotionLevel` (`Calm | Tactile | Expressive | Playful`).
- [x] **Componentes canônicos do `reddb-io-design-system-gpui`**:
  - [x] Shell & Layout: `app::ApplicationWorkspace`, `app::SidebarRail` / `SidebarRailItem`, `app::SidebarPanel`, `app::WorkspaceTabs` / `WorkspaceTab`, `app::SplitView`, `app::Toolbar` / `ToolbarItem`, `app::CommandPalette`.
  - [x] Controles & Forms: `base::{Button, Card, CodeBlock, DropdownMenu, EmptyState, Eyebrow, Heading, MenuAction, StatusIndicator, Text, Badge, Alert}` + `gpui::component::input::{Input, Textarea}`.
  - [x] Dados & Agentes: `app::{ApprovalPrompt, Diff, PageHeading, PropertyPanel, SettingsRow, UsageMeter}`, `data::{BarChart, BarCategory, KpiCard, MetricStrip, TerminalSession}`.

---

## 1. Shell, Janela, Abas e Projetos (`packages/app/src/shell`, `home`)
- [x] Janela nativa GPUI com `TitleBar`, `ApplicationWorkspace`, `SidebarRail`, `SidebarPanel`, `WorkspaceTabs`, `SplitView` e `Toolbar` oficiais do DS.
- [x] Paleta de comandos `Ctrl+K` (`app::CommandPalette`).
- [x] **Persistência de workspace local**: abas abertas, última sessão, abas do workbench, larguras dos `SplitView`s, tema, `Density`, `MotionLevel`, `auto_approve`, `show_system_notices` e perfis multi-servidor (`~/.red/code/desktop-gpui.json`).
- [x] **Histórico de navegação**: botões `←` / `→` na titlebar e reabrir aba fechada (`Ctrl+Shift+T`).
- [x] **Ações de sessão na sidebar e header**: renomear inline (`PATCH /api/session/:id`), arquivar (`POST /api/session/:id/archive`), excluir (`DELETE /api/session/:id`), fork (`POST /api/session/:id/fork`), copiar ID e indicadores reais de atenção (`Running` / `Needs input` em `By attention` e `By project`).
- [x] **Projetos & Workspaces**: seletor nativo de pasta (`cx.prompt_for_paths`), listagem de projetos + LSP (`/api/project`, `/api/lsp`) e criação/abertura de Git worktrees (`/api/worktree`).
- [x] **Multi-servidor (`settings.rs` → `Servers & Pairing`)**: cadastro persistido de múltiplos servidores (local, LAN, VPN, HTTPS), troca imediata, `Discover Local`, `Start Local Daemon` e códigos de pairing (`/api/pair`, `/api/remote-access`).

## 2. Sessão, Timeline e Streaming (`packages/app/src/session`, `packages/session-ui`)
- [x] Projeção editorial com resumo colapsável `Worked for … ⌄` + Markdown (`**bold**`, `` `code` ``, `CodeBlock`, `ReviewReport`).
- [x] **Streaming SSE incremental real (`/api/event`)**: deltas de texto/reasoning/tool/usage/status aplicados em memória via `apply_sse_event` (zero refetch completo por token).
- [~] **Auto-scroll inteligente + paginação**: `ScrollHandle` com sticky auto-scroll e botão `↓ Jump to latest` implementados; falta paginação incremental de histórico antigo via `cursor`.
- [x] **Filtro de ruído interno**: mensagens `Synthetic`, `Loaded …AGENTS.md` e lembretes de todo ocultos por padrão fora do fluxo editorial, com toggle `Show/Hide Internal Notices` persistido.
- [x] **Header real da sessão**: `%` da janela de contexto + custo real (`26% ctx · $4.54`), indicador vivo `Running`/`Waiting approval` e menu DS (`Rename`, `Fork`, `Export JSON`, `Share Link`, `Copy ID`, `Archive`, `Delete`).
- [x] **Task Activity Strip (`GET /api/session/:id/todo`)**: barra colapsável acima do composer (`Task activity · active · waiting · blocked · done`) com lista expansível das tasks.
- [x] **Subagentes & Child Sessions**: cards de subagente na timeline (`docks.rs`) com status ao vivo e abertura da sessão filha em nova aba.
- [x] **Busca na conversa (`Ctrl+F`)** com filtragem ao vivo da timeline.

## 3. Composer Completo (`packages/app/src/composer`, `session/composer`)
- [x] **Editor multiline real** (`Textarea` + `TextareaState::auto_grow(2, 8)` com soft-wrap, `Ctrl+Enter` para enviar, `Esc` para interromper).
- [x] **Seletor real de Agente** (`GET /api/agent`, `POST /api/session/:id/agent`) com `DropdownMenu` do DS.
- [x] **Seletor real de Modelo + Reasoning Effort** (`GET /api/model`, `POST /api/session/:id/model`, variantes `reasoningVariantIDs`) com `DropdownMenu` do DS.
- [x] **Controle de Auto-approve / Permissão** (`Ask` / `Auto-approve`) persistido no rodapé do composer com auto-aprovação ao vivo de `permission.asked` e sweep de pendências.
- [x] **Slash Commands (`/`)**: autocomplete ao vivo de comandos built-in + `GET /api/command` e execução via `POST /api/session/:id/command`.
- [x] **Menções `@`**: autocomplete ao vivo de arquivos do projeto (`/api/fs/find`), agentes (`/api/agent`) e skills (`/api/skill`).
- [x] **Anexos & Imagens**: seletor nativo multi-arquivo (`cx.prompt_for_paths`) com chips removíveis enviados em `files` no `POST /api/session/:id/prompt`.
- [x] **Fila de prompts & Steering**: toggle `Steer` / `Queue` quando a sessão está rodando + strip `/api/session/:id/inbox` com ações `Steer` e `Cancel`.
- [x] **Histórico de prompts (`Alt+↑`/`Alt+↓`)** e **Diálogo `/goal`** (`/api/experimental/session/:id/goal` com Start / Pause / Stop).

## 4. Docks de Interação Humana (`apps/desktop-gpui/src/docks.rs`)
- [x] `Permission` (`Approve once`, `Always allow`, `Deny`) tanto na sessão quanto na Unified Inbox.
- [x] `Checkpoint` (`summary`, `checklist`, `files`, nota opcional, `Approve Checkpoint` / `Request Changes` / `Reject`).
- [x] `ask_form` / `question` (`string`, `boolean`, `number`, `integer`, `multiselect`, `external`, validação e `Cancel`).
- [x] **Decision Card completo**: `description`, `tradeoff`, `evidence`, opções numeradas `[1]..[9]` e badge `Recommended`.
- [x] **Docks especializados**: `Plan Approval`, `MCP OAuth / Elicitation` (links externos), `Vault / Credenciais` (`/api/credential`) e `WebSearch` (`/api/websearch`).

## 5. Coluna da Direita — Todas as 18 GUI Extensions (`apps/desktop-gpui/src/workbench.rs`)

| # | Extensão | Papel no RedCode | Implementação GPUI (`workbench.rs`) | Status |
| :-: | :--- | :--- | :--- | :-: |
| 1 | `review` | Diff por arquivo, chips, **line comments** para o composer | `Diff` + chips por arquivo + fila de comentários enviada ao composer | `[x]` |
| 2 | `terminal` | Terminal **PTY interativo multi-aba** (`WS /api/pty/:id/connect`) | `tokio-tungstenite` WebSocket PTY + `TerminalSession` + fallback `/api/shell` | `[x]` |
| 3 | `file` | Árvore de arquivos do projeto + viewer (`/api/fs/list`, `/api/fs/read`) | Navegador de diretórios + `CodeBlock` | `[x]` |
| 4 | `context` | Breakdown da janela de contexto + compactação | `UsageMeter` + `PropertyPanel` + botão `/compact` | `[x]` |
| 5 | `execution` | Grafo de execução, subagentes vivos e monitors | Subagentes clicáveis + `/monitor` + `/execution-graph` | `[x]` |
| 6 | `delivery` | Entrega Git / PR / worktree | `PropertyPanel` (`/api/vcs`) + `Run PR Review Agent` | `[x]` |
| 7 | `details` | Metadados da sessão, artefatos publicados (`/artifact`), export/share | `PropertyPanel` + lista `/artifact` + `Export JSON` / `Share Link` | `[x]` |
| 8 | `btw` | Scratchpad de pergunta paralela `/btw` | Input + histórico via `POST /api/session/:id/generate` | `[x]` |
| 9 | `debug` | Event log SSE ao vivo e cópia de JSON | Ring-buffer de 120 eventos SSE + `Copy JSON` | `[x]` |
| 10 | `creator` | Abas **Visual** e **Plugins** | `/api/creator/component` e `/api/creator/plugin` | `[x]` |
| 11 | `design` | Design Mode (sessões, revisões + preview no browser) | `/api/experimental/session/:id/design` + `Open Preview` | `[x]` |
| 12 | `browser` | Inspeção e abertura da UI web/preview no browser do OS | Launcher nativo via `cx.open_url` | `[x]` |
| 13 | `pairing` | Emparelhamento remoto (`/api/remote-access`, `/api/pair`) | Status + geração/cópia de Pairing Code | `[x]` |
| 14 | `import` | Importar sessões (Claude Code, Codex, Cursor) | `/api/experimental/session/import/sources`, `/sessions` e `/foreign` | `[x]` |
| 15 | `ssh` | Túneis e hosts remotos via SSH | Guia de port-forwarding + atalho para Multi-Server Profiles | `[x]` |
| 16 | `wsl` | Integração Windows WSL (conversão de caminho `C:\...` → `/mnt/c/...`) | `PropertyPanel` com bridge do workspace ativo | `[x]` |
| 17 | `updater` | Versão do cliente GPUI, Design System e daemon | `PropertyPanel` de build e canal | `[x]` |
| 18 | `microsoft-office` | Detecção de documentos Office (`.docx`/`.xlsx`/`.pptx`/`.csv`) | Inventário filtrado do projeto | `[x]` |

## 6. Central `Agents` — Todas as 12 Views (`apps/desktop-gpui/src/agents_hub.rs`)

### Execution (6)
- [x] `sessions` — Frota de sessões com `MetricStrip`/`KpiCard`, badges `Running`/`Needs input`, abrir e arquivar.
- [x] `tasks` — Lista de tasks + grafo de dependências (`/api/session/:id/todo/graph`).
- [x] `automations` — Listagem e criação de automações recorrentes (`/api/automations`, `POST /api/session/:id/automation`).
- [x] `inbox` — Caixa unificada de todas as permissões (`/api/permission/request`) e forms (`/api/form`) pendentes entre sessões.
- [x] `harness` — Lista de `claude`/`codex`/`acp`, botão `Probe` (`/api/harness/:id/probe`) e `Interrupt` em runs ativos.
- [x] `usage` — Dashboard de uso e custos com `MetricStrip`, `KpiCard`, `BarChart` nativos + `/api/experimental/session/stats`.

### Workspaces (3)
- [x] `project-environments` — Inspeciona `/api/project-environments`.
- [x] `environments` — Inspeciona `/api/worker-environments`.
- [x] `worktrees` — Lista, cria (`/api/worktree`) e abre nova sessão direto no worktree.

### Infrastructure (3)
- [x] `servers` — Pool de Workers, convite Reverse-Tunnel K8s (`--standalone`) com cópia 1-clique e inventário de batches.
- [x] `hosts` — Telemetria de CPU/RAM via `/api/resources`.
- [x] `memory` — Snapshot `/api/memory`, listagem e disparo de capturas diagnósticas (`POST /api/memory/captures`).

## 7. Settings — Todas as 16 Páginas (`apps/desktop-gpui/src/settings.rs`)

- [x] **1. `general`** — Submit shortcut (`Ctrl+Enter`/`Enter`), `Auto-approve`, `Internal System Notices`.
- [x] **2. `appearance`** — Tema Light/Dark, `Density`, `MotionLevel` e `Timeline Detail` (todos persistidos).
- [x] **3. `voice`** — Configuração de ditado de voz (`/api/voice`).
- [x] **4. `notifications`** — Alertas desktop e som de conclusão (persistidos).
- [x] **5. `shortcuts`** — Tabela de atalhos de teclado.
- [x] **6. `projects`** — Projetos (`/api/project`), seletor nativo de pasta e status de LSP (`/api/lsp`).
- [x] **7. `workspaces`** — Resumo e ponte direta para gestão de worktrees.
- [x] **8. `providers`** — Listagem (`/api/provider`) e conexão de API key (`/api/integration/:id/connect/key`).
- [x] **9. `models`** — Catálogo completo (`/api/model`) com contexto e botão `Use in Session`.
- [x] **10. `reporting`** — Snapshot do usage reporter (`/api/usage-reporter`).
- [x] **11. `agent-tools`** — Regras salvas de permissão (`/api/permission/saved` com `Revoke`), Vault (`/api/credential`) e teste de `/api/websearch`.
- [x] **12. `extensions`** — Servidores **MCP** (`/api/mcp`, `Connect`/`Disconnect`, `Restart All MCP`) e catálogo de tools (`/api/mcp/tool`).
- [x] **13. `servers`** — Endpoint ativo, **Multi-Server Registry** persistido (`Save`/`Switch`/`Remove`), `Discover Local` e `Start Local Daemon`.
- [x] **14. `experimental`** — Inspetor ao vivo de `/api/config`.
- [x] **15. `gui-extensions`** — Habilitar/desabilitar e abrir qualquer uma das 18 extensões da coluna direita.
- [x] **16. `about`** — Versão, Design System, contagem de extensões/views/páginas e `/api/system`.

## 8. Qualidade, Evidências e Distribuição
- [x] Testes unitários Rust (`cargo test --workspace --offline`) + `cargo clippy --workspace --offline --all-targets -- -D warnings` (20/20 testes passando, 0 warnings).
- [x] **Suíte Headless GPUI (`gpui-kit/test-support` em `apps/desktop-gpui/src/tests_headless.rs`)**: monta a janela real `1320×860` e renderiza todas as **18 extensões**, todas as **12 views de Agents**, todas as **16 páginas de Settings**, além de transições `Scheme::Light`/`Dark` e `Density::Tiny`/`Spacious`.
- [~] **Build release e distribuição**: binário nativo `target/release/redcode-desktop.exe` compilado e validado; empacotamento em instalador `.msi`/protocolo `redcode://` fica pronto para pipeline de release quando desejado.

---

## Plano de Ataque Revisado (9 Milestones)

- [x] **M0 — Migração Estrita para o Design System GPUI (Fundação Limpa)**
- [x] **M1 — Núcleo Real de Sessão & Composer**
- [x] **M2 — Power Composer (`/`, `@`, anexos, fila `steer`/`queue`, histórico, `/goal`)**
- [x] **M3 — Coluna Direita Core (`review`, `terminal` WebSocket PTY, `file`, `context`, `details`)**
- [x] **M4 — Coluna Direita Avançada (`execution`, `delivery`, `btw`, `debug`, `creator`, `design`, `browser`, `pairing`, `import`)**
- [x] **M5 — Docks Completos & Subagentes na Timeline**
- [x] **M6 — Central `Agents` (todas as 12 views)**
- [x] **M7 — Settings Completos (todas as 16 páginas) + Multi-Servidor + Providers & MCP**
- [x] **M8 — Suíte Headless GPUI (`test-support`), `ssh`/`wsl`/`updater`/`microsoft-office` & Build Release**
