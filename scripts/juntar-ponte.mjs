// Em um app universal, o Tauri junta as metades (Apple Silicon e Intel) só do programa principal.
// Aqui entra a da ponte, `opendive-mcp`. Ela também é assinada antes do app, que não aceita uma parte sem
// assinatura: o compilador só assina sozinho a metade Apple Silicon.
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join } from 'node:path';

const target = process.env.CARGO_TARGET_DIR ?? join('src-tauri', 'target');
const built = (folder, name) => join(target, folder, 'release', name);
const halves = ['aarch64-apple-darwin', 'x86_64-apple-darwin'].map((half) => built(half, 'opendive-mcp'));

if (existsSync(built('universal-apple-darwin', 'opendive')) && halves.every(existsSync)) {
  const whole = built('universal-apple-darwin', 'opendive-mcp');
  execFileSync('lipo', ['-create', '-output', whole, ...halves], { stdio: 'inherit' });
  console.log(`Ponte universal: ${whole}`);
}

if (process.platform === 'darwin') {
  const identity = process.env.APPLE_SIGNING_IDENTITY || '-';
  const bridges = [built('universal-apple-darwin', 'opendive-mcp'), join(target, 'release', 'opendive-mcp')];
  for (const bridge of bridges.filter(existsSync)) {
    execFileSync('codesign', ['--force', '--sign', identity, '--identifier', 'dev.opendive.mcp', bridge], { stdio: 'inherit' });
  }
}
