// Run after npm run build -- --manifest from frontend/netwatch-ui.
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const manifest = JSON.parse(readFileSync("dist/.vite/manifest.json", "utf8"));
const sizes = new Map();
for (const { file } of Object.values(manifest)) {
  if (!file.endsWith(".js") || sizes.has(file)) continue;
  const data = readFileSync("dist/" + file);
  sizes.set(file, { bytes: data.length, gzip: gzipSync(data).length });
}

const loaded = new Set();
function include(key) {
  const chunk = manifest[key];
  if (loaded.has(chunk.file)) return;
  loaded.add(chunk.file);
  for (const dependency of chunk.imports ?? []) include(dependency);
}

function report(name, files) {
  let requests = 0, bytes = 0, gzip = 0;
  for (const file of files) {
    requests++;
    bytes += sizes.get(file).bytes;
    gzip += sizes.get(file).gzip;
  }
  console.log(name, { requests, bytes, gzip });
}

include("index.html");
report("Login", loaded);
const dashboard = "src/pages/DashboardPage.jsx";
if (!manifest[dashboard]?.isDynamicEntry || loaded.has(manifest[dashboard].file)) {
  throw new Error("Dashboard must remain separate from login");
}
include(dashboard);
report("Login + dashboard", loaded);
report("All JavaScript", sizes.keys());
const [largest, size] = [...sizes].sort((a, b) => b[1].bytes - a[1].bytes)[0];
console.log("Largest", largest, size);
if (size.bytes > 500_000) throw new Error("JavaScript chunk exceeds 500 kB");
if (loaded.size > 7) throw new Error("Login + dashboard exceeds 7 JavaScript requests");
