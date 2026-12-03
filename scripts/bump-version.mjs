// Usage: npm run bump -- 0.2.0
// Sets the same version in package.json, tauri.conf.json and Cargo.toml.
import { readFileSync, writeFileSync } from 'node:fs';

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(v || '')) {
  console.error('Usage: npm run bump -- 1.2.3');
  process.exit(1);
}
const edit = (file, fn) => writeFileSync(file, fn(readFileSync(file, 'utf8')));
edit('package.json', (s) => s.replace(/"version": "[^"]+"/, `"version": "${v}"`));
edit('src-tauri/tauri.conf.json', (s) => s.replace(/"version": "[^"]+"/, `"version": "${v}"`));
edit('src-tauri/Cargo.toml', (s) => s.replace(/^version = "[^"]+"/m, `version = "${v}"`));
console.log(`Version set to ${v}. Next: git commit -am "Release v${v}" && git tag v${v} && git push --follow-tags`);
