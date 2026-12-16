# Installation

Choose the distribution for the machine's role:

| Installation | Included | Best fit |
| --- | --- | --- |
| `npm install -g @reddb-io/redcode` | CLI/TUI, agent server, Console, embedded Design and RPC sidecar; no Desktop. | Terminal users and server hosts with npm |
| `mise use -g github:reddb-io/redcode@latest` | Full native distribution, including Desktop where supported. | Workstation installation without Node |
| Full native release archive | Same full distribution with desktop clients beside `redcode` where supported. | Manual workstation installation |
| `redcode-server-<target>` release archive | Same CLI/agent engine, Console, Design and sidecar, without Electron. | Coordinators, remote workers and headless hosts |

Download archives from [Releases](https://github.com/reddb-io/redcode/releases). Windows uses ZIP;
Linux and macOS use `tar.gz`. Verify them against the release's `SHA256SUMS` and keep one installation
method per machine. Desktop is included on Windows, macOS and Linux glibc; Linux musl archives omit it.

On x64, npm selects one compatible baseline binary. Linux packages declare glibc or musl;
optimized x64 variants remain available in release archives. Linux ARM64 is a build target;
32-bit ARM/Raspberry Pi OS is unsupported. Physical Pi execution still needs device acceptance.
Design shares Redcode's native executable, so there is no separate native Design package to install.

Full Windows, macOS and Linux glibc desktop archives include Rune and GPUI for x64 and ARM64.
Use `redcode desktop --rune` or `redcode desktop --native` to choose a client for one launch.
On macOS, keep both app bundles inside their extracted folders beside the CLI.
Both Linux desktop clients are built on Ubuntu 24.04. GPUI requires the XKB X11 runtime even for headless session checks.
On Ubuntu or Debian, install it with `sudo apt-get install libxkbcommon-x11-0`.
Extract the Linux archive to a permanent directory and run `redcode desktop --refresh` to register the
selected client in the applications menu and as the `redcode://` handler. This uses `xdg-mime`.
Repeat after moving the installation or switching the preferred client.

On Windows, extract the complete native ZIP and run `redcode-setup.exe` or `redcode desktop`.
[Redcode Setup](../apps/desktop-setup/README.md) installs **Redcode Native** under
`%LOCALAPPDATA%\Programs\Redcode Native` for the current user. It includes Rune, GPUI, the CLI,
RPC sidecar and file search. The Start Menu shortcut and `redcode://` links work after you move
or remove the extracted ZIP. Earlier Electron releases use a separate
**Redcode** installation under `%LOCALAPPDATA%\Programs\Redcode`.

On Windows, run `redcode desktop --refresh` from a complete archive to install, update or repair without
opening the app. `redcode desktop --path` only prints the path in the current distribution.
Close Redcode Native and its service before removing it in **Settings → Apps → Installed apps**.
Projects, sessions, credentials and settings are preserved. Manage npm and mise separately.

On Windows, npm's installation script makes the CMD, PowerShell and Git Bash launchers call the
native executable directly, without keeping a Node.js launcher running. Allow installation scripts
when installing with npm; installations made with `--ignore-scripts` retain the JavaScript launcher.

In the terminal UI, paste text or screenshots with Ctrl+V. If the terminal consumes that shortcut,
use Alt+V; Ctrl+Shift+V, Shift+Insert and right-click in the input are also supported. Provider setup
fields accept text through the same shortcuts. A terminal that does not forward a shortcut cannot
deliver that key to Redcode; Alt+V lets you paste without changing its global keybindings.

See the [README](../README.md#get-started) for the first session and the [clients guide](clients.md) for CLI, Desktop and server commands.
