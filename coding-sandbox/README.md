# GreenCube coding sandbox

This image is the trusted, fail-closed runner for automatic coding-agent
verification. It receives only fixed runner/task identifiers, copies the
read-only project mount into temporary memory, rejects links and special
files, and runs without host write access or a network.

The preferred setup is **Workbench → Agents → coding agent → Set up
secure runner**. GreenCube builds the bundled Dockerfile and runner with the
content fingerprint expected by that exact app binary.

For a manual build from the repository root, calculate the same fingerprint
and use its content-qualified tag:

```powershell
$fingerprint = node -e "const c=require('crypto'),f=require('fs');const h=c.createHash('sha256');h.update(Buffer.from('greencube-coding-sandbox-content-v1\0'));for(const p of ['coding-sandbox/Dockerfile','coding-sandbox/runner.rs']){const b=f.readFileSync(p),n=Buffer.alloc(8);n.writeBigUInt64BE(BigInt(b.length));h.update(n);h.update(b)}process.stdout.write(h.digest('hex'))"

docker image build --pull `
  --build-arg "GREENCUBE_SANDBOX_CONTENT=$fingerprint" `
  --tag "greencube-coding-sandbox:2-$fingerprint" `
  --file coding-sandbox/Dockerfile `
  coding-sandbox
```

GreenCube resolves that tag to an immutable image ID and verifies the Linux
image, the `com.greencube.coding-sandbox.schema=2` label, and the matching
`com.greencube.coding-sandbox.content` fingerprint before each run. Automatic
validation never pulls, builds, or falls back to a host command.
