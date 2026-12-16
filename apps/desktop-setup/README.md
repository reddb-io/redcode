# Redcode Setup for Windows x64 and ARM64

Extract the full ZIP before opening `redcode-setup.exe`. Keep the files together.
Setup installs both Rust clients for the current user and opens Rune by default.
It needs neither administrator privileges nor a separate installation of Electron, Bun or Node.

Both clients use the included `redcode-preview.exe` to host **Browser** tabs inside the workspace. Browser tabs require the Microsoft Edge WebView2 Runtime on Windows. Neither desktop starts a browser until requested.

| Command from the extracted archive | Action |
| --- | --- |
| `redcode-setup.exe --verify` | Check file sizes and SHA-256 hashes without installing. |
| `redcode desktop --refresh` | Install, update or repair files and Windows registration without opening a window. |
| `redcode desktop --rune` | Start Rune once. |
| `redcode desktop --native` | Start GPUI once. |
| `redcode desktop --default native` | Save GPUI as the preferred client. |
| `redcode desktop --default rune` | Switch back to Rune. |

The **Redcode Native** shortcut uses your saved choice. `REDCODE_DESKTOP_ENGINE` can override it.
Windows sends `redcode://` links to the installed launcher. Both clients handle session links,
folder links and new drafts. Confirm the folder before using it. A prompt in a link is never
submitted automatically. A Console sign-in return goes to Rune, which owns that login window.

Setup copies a fixed list of files into a versioned directory under
`%LOCALAPPDATA%\Programs\Redcode Native`. Each new installation is verified before registration.
Verify the ZIP against a trusted release checksum separately. The included manifest checks
the integrity of the extracted files and does not authenticate the publisher.

Close the clients and their service before repair or removal. Use **Settings → Apps → Installed apps →
Redcode Native → Uninstall**. Setup leaves project and session data alone. If it still owns the
link handler, it restores a previous Redcode desktop installation when its executable and ownership
record are still present. Locked older versions can be collected on a later refresh.

## Development

Build and test the installer from the workspace root on Windows.

```powershell
cargo +1.100.1 build --locked --release -p redcode-desktop-setup
cargo +1.100.1 test --locked --release -p redcode-desktop-setup
```

Set `REDCODE_TEST_NATIVE_PACKAGE` to an extracted native archive to exercise its real payload.
With that variable set, `bun run smoke:rune` renders a session using the CLI and Rune from
the archive and verifies the same linked session with GPUI. Use `bun run smoke:rune --cold-start`
to delay the first health check and make the project index temporarily unavailable.
The installer tests use temporary directories and a separate registry key. The packaging job reads
`native/<platform>/` for GPUI and Setup and `rune/<platform>/` for [Rune](../desktop-rune/README.md)
and its notices. Server and npm packages omit them.
