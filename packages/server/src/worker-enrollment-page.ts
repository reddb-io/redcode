export const workerEnrollmentPage = `<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer"><title>Join as a Redcode worker</title>
<style>
:root{color-scheme:light dark;font:15px/1.6 system-ui}body{max-width:680px;margin:8vh auto;padding:24px}
h1{font-size:26px}h2{font-size:17px;margin-top:24px}p{opacity:.82}pre{white-space:pre-wrap;overflow-wrap:anywhere;padding:16px;border:1px solid #8886;border-radius:8px}
button{font:inherit;padding:8px 16px;border:1px solid #8886;border-radius:6px;cursor:pointer}
</style>
<h1>Join as a Redcode worker</h1>
<h2>Option 1: Reverse tunnel (Kubernetes, Raspberry Pi, or behind NAT)</h2>
<p>The worker opens an outbound WebSocket to the coordinator so no inbound port needs to be exposed. Save the reconnect token file on persistent storage to survive Pod restarts.</p>
<pre id="tunnel-command">This invitation link is incomplete.</pre><button id="copy-tunnel" hidden>Copy tunnel command</button>
<h2>Option 2: Direct connection (LAN or VPN)</h2>
<p>Run this command on a worker machine reachable from the coordinator. It will ask for a project directory and reachable worker address.</p>
<pre id="command">This invitation link is incomplete.</pre><button id="copy" hidden>Copy direct command</button>
<p>The invitation expires after 10 minutes and works once. Keep this link private.</p>
<p id="status" role="status"></p>
<script>
const code = location.hash.slice(1)
if (/^[A-Za-z0-9_-]{43}$/.test(code) && /^[a-zA-Z0-9.:[\\]%-]+$/.test(location.hostname)) {
  const link = location.origin + "/auth/worker#" + code
  const direct = "redcode workers join '" + link + "'"
  const tunnel = "redcode workers connect --standalone '" + link + "' --directory /workspace --token-file /var/lib/redcode/worker-token.json --health-port 8081"
  document.getElementById('command').textContent = direct
  document.getElementById('tunnel-command').textContent = tunnel
  const bind = (id, text, label) => {
    const btn = document.getElementById(id)
    btn.hidden = false
    btn.onclick = async () => {
      try { await navigator.clipboard.writeText(text); document.getElementById('status').textContent = label + ' copied.' }
      catch { document.getElementById('status').textContent = 'Select and copy the command above.' }
    }
  }
  bind('copy', direct, 'Direct command')
  bind('copy-tunnel', tunnel, 'Tunnel command')
}
</script></html>`
