# Redcode Reverse-Tunnel Workers on Kubernetes (ARM64 / Raspberry Pi & x86_64)

Run headless Redcode workers inside a home Kubernetes cluster (for example, Raspberry Pi ARM64 nodes) or remote build hosts behind NAT without exposing inbound worker ports.

Each Pod runs a single foreground command:

```sh
redcode workers connect --standalone \
  --directory /workspace \
  --token-file /var/lib/redcode/worker-token.json \
  --health-port 8081
```

How it works:
1. `--standalone` boots an isolated loopback Redcode server (`127.0.0.1:0` with an ephemeral random password that never leaves the Pod).
2. On first boot, the worker redeems `REDCODE_WORKER_INVITATION` over an outbound WebSocket (`ws(s)://<coordinator>/api/workers/tunnel`).
3. The coordinator issues a scoped reconnect token valid **only** for `/api/workers/tunnel` of that worker identity (it returns `401` on all other coordinator APIs).
4. `--token-file` persists the reconnect token (`0600`) onto the Pod's PVC so subsequent restarts reconnect automatically without a new invitation.
5. `--health-port 8081` serves `/healthz` (process liveness) and `/readyz` (`200` when the reverse tunnel is connected, `503` while reconnecting).

## Quick Start

### 1. Build & push a multi-arch worker image

```sh
docker buildx build \
  --platform linux/arm64,linux/amd64 \
  -f deploy/k8s-worker/Dockerfile \
  -t ghcr.io/<your-org>/redcode-worker:latest \
  --push .
```

Update `image:` in `statefulset.yaml` if using your own registry.

### 2. Generate a reverse-tunnel invitation in Redcode Desktop

1. Open **Agents → Servers → Workers → Invite / Tunnel (K8s)**.
2. Give the worker a name (e.g. `rpi-01`) and tags (e.g. `k8s,arm64,rpi`).
3. Click **Create invitation**, select **Reverse Tunnel (K8s / NAT)**, and copy the invitation link.

### 3. Deploy to Kubernetes

```sh
kubectl apply -f deploy/k8s-worker/namespace.yaml

kubectl -n redcode-workers create secret generic redcode-worker-auth \
  --from-literal=REDCODE_WORKER_INVITATION='<paste-invitation-link>' \
  --from-literal=ANTHROPIC_API_KEY='<optional-provider-key>'

kubectl apply -k deploy/k8s-worker
kubectl -n redcode-workers logs -f statefulset/redcode-worker
```

Once connected, `rpi-01` appears **online** with a `Reverse tunnel` badge in Redcode Desktop, and you can dispatch concurrent tasks targeting tags `k8s,arm64`.

### Scaling multiple Raspberry Pi workers

Because each worker identity has its own scoped reconnect token and workspace checkout, create one invitation + Secret + Deployment/StatefulSet per worker identity (`rpi-01` .. `rpi-08`), or bootstrap each Pod once and let its PVC retain `/var/lib/redcode/worker-token.json`.
