import { readFile, writeFile, mkdir, stat } from "node:fs/promises";
import path from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
import { ESLint } from "eslint";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repository = path.resolve(root, "../..");
const evidence = path.join(repository, "docs/migration/phase-10/evidence/pilot-eslint.json");
const entries = ["src/main.jsx", "vite.config.js", "src/lib/api.test.js"];
const extensions = [".jsx", ".js", ".mjs", ".cjs"];
const visited = new Set();
const imports = [];
const resources = new Set();
const unresolved = [];
const relative = file => path.relative(root, file).split(path.sep).join("/");
async function exists(file) {
  try { return (await stat(file)).isFile(); } catch { return false; }
}
async function resolveImport(source, specifier) {
  if (!specifier.startsWith(".") && !specifier.startsWith("@/")) return null;
  const base = specifier.startsWith("@/") ? path.resolve(root, "src", specifier.slice(2)) : path.resolve(path.dirname(source), specifier);
  if (!base.startsWith(`${root}${path.sep}`)) {
    unresolved.push({ source: relative(source), specifier, reason: "Import escapes frontend root" });
    return null;
  }
  for (const candidate of [base, ...[...extensions, ".ts", ".tsx", ".d.ts"].map(extension => base + extension), ...extensions.map(extension => path.join(base, `index${extension}`))]) {
    if (await exists(candidate)) return candidate;
  }
  unresolved.push({ source: relative(source), specifier, reason: "Local import could not be resolved" });
  return null;
}
async function visit(file) {
  if (visited.has(file)) return;
  visited.add(file);
  const source = await readFile(file, "utf8");
  const specifiers = new Set();
  const staticImports = /\b(?:import|export)\s+(?:[^;"']*?\s+from\s+)?["']([^"']+)["']/g;
  const dynamicImports = /\bimport\s*\(\s*(["'])([^"']+)\1\s*\)/g;
  for (const match of source.matchAll(staticImports)) specifiers.add(match[1]);
  for (const match of source.matchAll(dynamicImports)) specifiers.add(match[2]);
  const allDynamic = [...source.matchAll(/\bimport\s*\(/g)].length;
  const literalDynamic = [...source.matchAll(dynamicImports)].length;
  if (allDynamic !== literalDynamic) unresolved.push({ source: relative(file), reason: "Computed dynamic import requires explicit graph support" });
  for (const specifier of specifiers) {
    const dependency = await resolveImport(file, specifier);
    imports.push({ source: relative(file), specifier, resolved: dependency ? relative(dependency) : null });
    if (dependency && extensions.includes(path.extname(dependency))) await visit(dependency);
    else if (dependency) {
      resources.add(relative(dependency));
      if (/\.tsx?$/.test(dependency) && !dependency.endsWith(".d.ts")) unresolved.push({ source: relative(file), specifier, reason: "Runtime TypeScript requires a configured TypeScript lint parser" });
    }
  }
}
try {
  for (const entry of entries) await visit(path.join(root, entry));
  const files = [...visited].sort();
  const eslint = new ESLint({ cwd: root });
  const results = await eslint.lintFiles(files);
  const errors = results.reduce((sum, item) => sum + item.errorCount, 0);
  const warnings = results.reduce((sum, item) => sum + item.warningCount, 0);
  const formatter = await eslint.loadFormatter("stylish");
  const report = {
    scope: "Transitive local imports from src/main.jsx, plus Vite config and API contract tests; excludes inactive legacy pages",
    node_version: process.version, eslint_version: ESLint.version,
    source_sha256: Object.fromEntries(await Promise.all(files.map(async file => [relative(file), createHash("sha256").update(await readFile(file)).digest("hex")]))),
    entries, files: files.map(relative), resources: [...resources].sort(), imports,
    unresolved, error_count: errors, warning_count: warnings,
    status: errors === 0 && warnings === 0 && unresolved.length === 0 ? "PASS" : "FAIL",
    results: results.map(item => ({ file: relative(item.filePath), error_count: item.errorCount, warning_count: item.warningCount, messages: item.messages })),
  };
  await mkdir(path.dirname(evidence), { recursive: true });
  await writeFile(evidence, JSON.stringify(report, null, 2) + "\n");
  const formatted = formatter.format(results);
  if (formatted) console.log(formatted);
  if (unresolved.length) console.error("Unresolved graph entries:", unresolved);
  console.log(`Pilot ESLint ${report.status}: ${files.length} active/config/test files; ${errors} errors, ${warnings} warnings, ${unresolved.length} unresolved imports.`);
  console.log(`Evidence: ${path.relative(root, evidence)}`);
  if (report.status !== "PASS") process.exitCode = 1;
} catch (error) {
  await mkdir(path.dirname(evidence), { recursive: true });
  await writeFile(evidence, JSON.stringify({status:"FAIL", entries, error:error.message},null,2)+"\n");
  console.error(error.message);
  process.exitCode = 1;
}
