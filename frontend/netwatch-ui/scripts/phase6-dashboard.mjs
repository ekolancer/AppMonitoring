// From frontend/netwatch-ui, run node scripts/phase6-dashboard.mjs with Playwright and Chrome.
import process from "node:process";
import { build } from "vite";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || "playwright");

async function bundle(ref) {
  const root = ref ? mkdtempSync(join(tmpdir(), "phase6-")) : process.cwd();
  try {
    if (ref) {
      const input = execFileSync("git", ["archive", ref, "src"], { maxBuffer: 32e6 });
      execFileSync("tar", ["-xf", "-", "-C", root], { input });
      symlinkSync(join(process.cwd(), "node_modules"), join(root, "node_modules"));
    }
    const src = join(root, "src");
    const result = await build({
      root, configFile: false, logLevel: "error", resolve: { alias: { "@": src } },
      plugins: [{
        name: "local-dashboard", enforce: "pre",
        resolveId(id) { if (id === "fixture") return join(src, "fixture.jsx"); },
        transform(code, id) {
          if (id.endsWith("/src/App.jsx")) return code.replace("function AppInner()", "export function AppInner()");
        },
        load(id) {
          if (id === join(src, "fixture.jsx")) return `
            import React from 'react';
            import {createRoot} from 'react-dom/client';
            import './index.css';import './globals.css';import './theme.css';import './shell.css';import './dashboard.css';
            import {AuthProvider,useAuth} from './context/AuthContext';
            import {AppInner} from './App';
            localStorage.setItem('appmon-dashboard-layout',location.hash.slice(1)||'table');
            function Test(){
              const {auth,login}=useAuth();
              React.useEffect(()=>login({username:'fixture',role:window.role,access_token:'fixture',expires_in:3600}),[login]);
              return auth?<AppInner/>:null;
            }
            createRoot(document.querySelector('main')).render(<AuthProvider><Test/></AuthProvider>);`;
        },
      }],
      build: { write: false, rollupOptions: { input: "fixture" } },
    });
    assert(result.output.find(x => x.isEntry).code.includes("window.role"));
    return { js: result.output.find(x => x.isEntry).code,
      css: result.output.filter(x => x.fileName.endsWith(".css")).map(x => x.source).join("\n") };
  } finally {
    if (ref) rmSync(root, { recursive: true, force: true });
  }
}

const types = ["healthy", "degraded", "unstable", "down", "application_error", "maintenance", "unknown", "stale"];
const labels = ["Healthy", "Degraded", "Unstable", "Down", "Application Error", "Maintenance", "Unknown", "Stale"];
const iso = time => new Date(time).toISOString();
const revision = n => "12345678-1234-1234-1234-123456789012:" + n;
async function fixture(browser, assets, { count = 1000, role = "user", width = 1200, mixed = false, modern = true }) {
  const domains = Array.from({ length: count }, (_, i) => ({
    domain: "api-" + i + ".example", domain_id: String(i + 1), is_active: true,
    in_use: !mixed || i % 8 !== 5, tags: i % 2 ? "Ops" : "Core",
  }));
  const clock = { start: 0, version: 1, failed: false };
  const logs = [], errors = [], streams = new Set();
  function record(res, path, fn) {
    const socket = res.socket;
    if (!socket) return;
    const before = socket.bytesWritten;
    fn();
    // Node can buffer res.write() until the next tick, especially SSE frames.
    // Keep the original timestamp for the measurement window.
    const entry = { path, time: Date.now(), bytes: 0, code: res.statusCode };
    logs.push(entry);
    process.nextTick(() => { entry.bytes = socket.bytesWritten - before; });
  }
  function emit(res, heartbeat = false) {
    res.write(heartbeat ? ": heartbeat\n\n" : "id: " + revision(clock.version) + "\nevent: revision\ndata: {}\n\n");
  }
  const beat = setInterval(() => {
    for (const res of streams) record(res, "frame", () => emit(res, true));
  }, 10000);
  function revise() {
    clock.version++;
    for (const res of streams) record(res, "frame", () => emit(res));
  }
  const server = createServer((req, res) => {
    const url = new URL(req.url, "http://localhost");
    if (url.pathname === "/") {
      res.setHeader("Content-Type", "text/html");
      return res.end('<!doctype html><html data-theme="dark"><style>' + assets.css +
        '</style><main style="height:100vh"></main><script>window.role="'+role+'"</script><script type="module" src="/app.js"></script></html>');
    }
    if (url.pathname === "/app.js") {
      res.setHeader("Content-Type", "application/javascript");
      return res.end(assets.js);
    }
    if (!url.pathname.startsWith("/api/")) return res.end();
    const path = url.pathname.slice(4);
    if (!clock.start) clock.start = Date.now();
    const version = revision(clock.version);
    const measured = mixed ? clock.start : clock.start - 30000 + (clock.version - 1) * 60000;
    const since = url.searchParams.get("since");
    if (path === "/monitor/results/events") {
      streams.add(res);
      res.on("close", () => streams.delete(res));
      return record(res, path, () => {
        res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache" });
        emit(res);
      });
    }
    const data = {
      "/auth/me": { role, username: "fixture" },
      "/monitor/domains": domains, "/config": { revision: 1, settings: {} }, "/config/intervals": {},
      "/monitor/status": { enabled: true, interval: 60, interval_label: "60s", observed_at: iso(Date.now()) },
      "/health": { status: "healthy", storage: [] }, "/notifications": { total: 0, items: [] },
      "/incidents": { total: 0, incidents: [] }, "/history": { total: 0, results: [] },
      "/history/global-trend": { days: [] }, "/monitor/dashboard-filter": null,
    };
    const summary = path === "/monitor/results/summary";
    if (summary) {
      data[path] = { mode: since ? "delta" : "full", revision: version, base_revision: since,
        total: count, removed_domains: [], results: since === version ? [] : domains.map(({ domain }, i) => {
          const k = mixed ? i % 8 : 0;
          const time = measured - (k === 7 ? 300000 : 0);
          return { domain, checked_at: k === 6 ? null : iso(time), flapping: k === 2,
            http: k === 6 ? null : { online: k !== 3, status_code: k === 3 ? null : k === 4 ? 503 : 200,
              status_mismatch: k === 4, latency_threshold_exceeded: k === 1, latency_ms: i % 97 },
            ssl: { valid: true, grade: "A", days_remaining: 56 },
            ...(modern ? { security_grade: "A", latency_samples: Array.from({ length: 16 },
              (_, j) => [time - j * 60000, (i + j) % 97]) } : {}) };
        }) };
    }
    if (!(path in data)) errors.push(path);
    record(res, path, () => {
      res.setHeader("Content-Type", "application/json");
      if (summary && clock.failed) {
        res.statusCode = 503;
        return res.end(JSON.stringify({ detail: "Fixture offline" }));
      }
      if (["/monitor/domains", "/config", "/config/intervals"].includes(path)) {
        res.setHeader("ETag", '"stable"');
        if (req.headers["if-none-match"]) { res.statusCode = 304; return res.end(); }
      }
      res.end(JSON.stringify(data[path] ?? null));
    });
  });
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  const layout = mixed ? "table" : "list";
  const page = await browser.newPage({ viewport: { width, height: 820 } });
  page.setDefaultTimeout(12000);
  page.on("pageerror", error => errors.push(error.message));
  const close = async () => {
    clearInterval(beat);
    await page.close();
    server.closeAllConnections();
    server.close();
  };
  try {
    await page.goto("http://127.0.0.1:" + server.address().port + "/#" + layout);
    await page.locator(!count ? ".dashboard-selection" : mixed ? ".fleet-row" : ".monitor-domain-card").first().waitFor();
    return { page, logs, errors, clock, close, revise, disconnect() { for (const stream of streams) stream.end(); } };
  } catch (error) {
    await close();
    throw new Error(error.message + " " + errors.join(", "));
  }
}

function metrics(logs) {
  const counts = {};
  for (const { path } of logs) if (path !== "frame") counts[path] = (counts[path] || 0) + 1;
  return { requests: Object.values(counts).reduce((a,b) => a+b,0),
    bytes: logs.reduce((sum, item) => sum + item.bytes, 0),
    frameBytes: logs.reduce((sum, item) => sum + (item.path === "frame" ? item.bytes : 0), 0), counts };
}

async function measure(browser, ref, assets) {
  const f = await fixture(browser, assets, { modern: !ref });
  try {
    let lastObserved, received;
    f.page.on("response", async response => {
      if (!response.url().includes("/monitor/results/summary") || !response.ok()) return;
      const data = await response.json();
      if (!data.results.length) return;
      lastObserved = Date.parse(data.results[0].checked_at);
      if (data.revision === revision(2)) received ??= Date.now();
    });
    const start = f.clock.start + 3000;
    assert(Date.now() < start, "Warm-up exceeded 3 seconds");
    assert.equal(await f.page.locator(".monitor-domain-card").count(), 1000);
    await wait(start + 28000 - Date.now());
    const emittedAt = Date.now();
    f.revise();
    await wait(start + 60000 - Date.now());
    assert.deepEqual(f.errors, []);
    const active = f.logs.filter(x => x.time >= start && x.time < start + 60000);
    const result = { ref: ref || "phase6", initial: metrics(f.logs.filter(x => x.time < start)),
      active: metrics(active), ageSeconds: (start + 60000 - lastObserved) / 1000,
      firstResultAfterRevisionMs: received - emittedAt };
    assert(Number.isFinite(result.firstResultAfterRevisionMs));
    if (!ref) assert(result.active.frameBytes > 0, "Missing active SSE frame bytes");
    console.log(JSON.stringify(result));
    return result;
  } finally { await f.close(); }
}

async function verify(browser, assets, count, width, role) {
  const f = await fixture(browser, assets, { count, width, role, mixed: true });
  const { page, logs, errors } = f;
  const button = name => page.getByRole("button", { name, exact: true });
  const rows = page.locator(".fleet-row");
  const check = key => page.locator("[data-health-filter=" + key + "]");
  try {
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    if (!count) {
      assert.equal(await rows.count(), 0);
      assert.match(await page.locator(".dashboard-selection").innerText(), /0 dari 0 domain/);
      assert.equal(await page.locator(".fleet-table").count(), 0);
      assert.deepEqual(errors, []);
      console.log("empty", width, "ok");
      return;
    }
    assert(await page.locator(".fleet-scroll").evaluate(el => el.scrollWidth <= el.clientWidth));
    await rows.first().locator(".ft-name button").focus();
    await page.keyboard.press("Control+End");
    assert.equal(await page.evaluate(() => document.activeElement.textContent), "api-" + (count - 1) + ".example");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog");
    await dialog.waitFor();
    assert.equal(await dialog.getByRole("button", { name: "Diagnostik", exact: true }).count(), role === "admin" ? 1 : 0);
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "hidden" });
    await page.waitForFunction(() => document.activeElement.closest(".ft-menu") !== null);
    const seen = new Set();
    for (const [i, type] of types.entries()) {
      const card = check(type);
      const expected = Number(await card.locator("strong").textContent());
      assert.equal(expected, count / 8, type);
      await card.click();
      assert.equal(Number(await page.locator(".dashboard-count strong").first().textContent()), expected);
      let matched = 0;
      for (;;) {
        const batch = await rows.evaluateAll(items => items.map(row => [
          row.querySelector(".ft-name button").textContent, row.querySelector(".ft-state").textContent,
        ]));
        for (const [domain, label] of batch) {
          assert.equal(label, labels[i]);
          assert.equal(Number(domain.match(/\d+/)[0]) % 8, i);
          assert(!seen.has(domain));
          seen.add(domain);
          matched++;
        }
        if (await button("Halaman berikutnya").isDisabled()) break;
        await button("Halaman berikutnya").click();
      }
      assert.equal(matched, expected);
    }
    assert.equal(seen.size, count);
    await check("healthy").click();
    await button("Layar penuh").click();
    const stamp = page.locator(".wall-update time");
    const before = await stamp.getAttribute("datetime");
    f.clock.failed = true;
    f.revise();
    await page.locator(".wall-link[data-failed=true]").waitFor();
    assert.equal(await stamp.getAttribute("datetime"), before);
    assert.match(await page.locator(".monitor-sync").innerText(), /Hasil terakhir tetap ditampilkan/);
    assert.match(await page.locator(".monitor-sync").innerText(), /Filter .* dijeda/);
    assert.match(await rows.first().innerText(), /Gagal refresh/);
    // A failed refresh must preserve actual readings, not just the row count.
    const retained = await rows.evaluateAll(items => items.map(row => [
      row.querySelector(".ft-name button").textContent, row.querySelector(".ft-http").textContent,
    ]));
    assert(retained.length > 0);
    for (const [domain, http] of retained) {
      const kind = Number(domain.match(/\d+/)[0]) % 8;
      const status = kind === 3 || kind === 6 ? "—" : kind === 4 ? "503" : "200";
      assert.equal(http.trim(), "HTTP " + status, domain);
    }
    assert.equal(await page.locator(".fleet-scroll").getAttribute("aria-rowcount"), String(count + 1));
    f.clock.failed = false;
    await button("Coba lagi").first().click();
    await page.locator(".wall-link[data-failed=false]").waitFor();
    assert.equal(await check("healthy").getAttribute("aria-pressed"), "true");
    assert.notEqual(await stamp.getAttribute("datetime"), before);
    if (count === 16) {
      const stable = await stamp.getAttribute("datetime");
      await page.context().setOffline(true);
      await page.getByText("Luring", { exact: true }).waitFor();
      f.disconnect();
      await page.locator(".monitor-sync[data-failed=true]").waitFor();
      assert.equal(await stamp.getAttribute("datetime"), stable);
      await page.context().setOffline(false);
      await button("Coba lagi").first().click();
      await page.locator(".monitor-sync[data-failed=false]").waitFor();
      await page.getByText("Terhubung langsung", { exact: true }).waitFor();
      console.log("offline, reconnect ok");
    }
    await button("Keluar layar penuh").click();
    assert.deepEqual(errors, []);
    console.log("matrix", role, width, seen.size, "ok");
    if (count === 1000) {
      await page.evaluate(() => {
        Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
        Object.defineProperty(document, "hidden", { configurable: true, value: true });
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await wait(500);
      const marker = logs.length;
      f.revise();
      await wait(61000);
      const duringPause = logs.slice(marker);
      const hidden = metrics(duringPause);
      assert(duringPause.some(entry => entry.path === "frame" && entry.bytes > 0),
        "Expected SSE activity while dashboard polling was paused");
      console.log("hidden", hidden);
      // AuthContext checks session revocation even when dashboard polling pauses.
      assert.deepEqual(Object.keys(hidden.counts), ["/auth/me"]);
      assert([2, 3].includes(hidden.requests));
      const resumed = page.waitForResponse(r => r.url().includes("/monitor/results/summary") && r.ok());
      await page.evaluate(() => {
        delete document.hidden;
        delete document.visibilityState;
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await page.waitForFunction(() => document.visibilityState === "visible");
      await resumed;
      assert.deepEqual(errors, []);
      console.log("resume ok");
    }
  } finally { await f.close(); }
}

const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
  const current = await bundle();
  if (!process.argv.includes("--measure")) {
    await Promise.all([[0, 360, "user"], [16, 360, "user"], [1000, 1280, "admin"]]
      .map(args => verify(browser, current, ...args)));
  }
  if (!process.argv.includes("--ui")) {
    const versions = ["5b6f76f", "2d8e066", null];
    const builds = await Promise.all(versions.map(ref => ref ? bundle(ref) : current));
    const results = await Promise.all(versions.map((ref, i) => measure(browser, ref, builds[i])));
    const [baseline, , currentRun] = results;
    const reduction = key => 100 * (1 - currentRun.active[key] / baseline.active[key]);
    console.log("Active traffic reduction vs 5b6f76f", {
      requestsPct: reduction("requests").toFixed(2),
      bytesPct: reduction("bytes").toFixed(2),
    });
    assert(currentRun.active.requests <= baseline.active.requests * 0.4,
      "Active dashboard requests must decrease by at least 60% vs 5b6f76f");
  }
} finally { await browser.close(); }
