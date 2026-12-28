// Playwright uses the real React pages with API responses and a PDF captured by the PostgreSQL fixture.
const assert = require("node:assert/strict");
const { readFile } = require("node:fs/promises");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

// Independent arithmetic for the November WIB fixture, in seconds from midnight.
function checkNovember(list, report) {
  const excluded = (100 - 40) + (130 - 80) - (100 - 80);
  const eligible = 720 - excluded;
  const up = 40 + 120 + 60;
  const down = 50 + 120;
  const observed = up + down;
  const round = value => Number(value.toFixed(4));
  const expected = {
    eligible_secs: eligible,
    maintenance_excluded_secs: excluded,
    known_up_secs: up,
    known_down_secs: down,
    observed_secs: observed,
    unknown_secs: eligible - observed,
    coverage_pct: round(100 * observed / eligible),
    availability_time_pct: round(100 * up / observed),
    mttr_secs: round((50 + (400 - 360) + (451 - 420)) / 3),
    mtta_secs: 380 - 360,
    mtta_sample_count: 1,
    unacknowledged_incident_count: 1,
    latency_sample_count: 3,
    p50_latency_ms: 100,
    p95_latency_ms: 100 + (160 - 100) * 0.9,
    p99_latency_ms: 100 + (160 - 100) * 0.98,
  };
  for (const [key, value] of Object.entries(expected)) assert.equal(report[key], value, key);
  assert.equal(report.downtime_tolerance.allowed_secs, (360 - excluded) * 0.1 + 360 * 0.05);
  assert.deepEqual(list.domains.find(row => row.domain === "reconcile.example"), report);
  const empty = list.domains.find(row => row.domain === "no-observations.example");
  assert.equal(empty.coverage_pct, 0);
  for (const key of ["availability_time_pct", "mtta_secs", "mttr_secs", "p95_latency_ms"]) {
    assert.equal(empty[key], null, key);
  }
}

async function verify(directory) {
  const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
  const frontend = path.resolve(__dirname, "../../../frontend/netwatch-ui");
  const { createServer } = await import(pathToFileURL(require.resolve("vite", { paths: [frontend] })));
  const fixture = path.resolve(directory);
  const load = name => readFile(path.join(fixture, name));
  const list = JSON.parse(await load("sla-list.json"));
  const report = JSON.parse(await load("sla-detail.json"));
  checkNovember(list, report);
  const pdf = await load("sla.pdf");
  const domainPdf = await load("sla-domain.pdf");
  const performancePdf = await load("performance.pdf");
  assert(!domainPdf.equals(pdf), "Single-domain and all-domain PDFs must differ");
  process.chdir(frontend);
  const server = await createServer({
    root: frontend,
    server: { host: "127.0.0.1", port: 0, strictPort: true, watch: null },
    plugins: [{
      name: "phase5-fixture",
      configureServer(vite) {
        vite.middlewares.use("/__phase5", async (_request, response) => {
          const html = await vite.transformIndexHtml("/__phase5", '<!doctype html><div id="root"></div><script type="module" src="/phase5-fixture.jsx"></script>');
          response.setHeader("Content-Type", "text/html");
          response.end(html);
        });
      },
      resolveId(id) {
        if (id === "/phase5-fixture.jsx") return path.join(frontend, "phase5-fixture.jsx");
      },
      load(id) {
        if (id !== path.join(frontend, "phase5-fixture.jsx")) return;
        return `
          import React from "react";
          import { createRoot } from "react-dom/client";
          import { AuthProvider } from "/src/context/AuthContext.jsx";
          import { AnalyticsPage } from "/src/pages/AnalyticsPage.jsx";
          import { DomainAnalyticsPage } from "/src/pages/DomainAnalyticsPage.jsx";
          import { ReportsPage } from "/src/pages/ReportsPage.jsx";
          const domains = [
            { domain: "reconcile.example" }, { domain: "no-observations.example" },
          ];
          if (location.search === "?view=reports") domains.push({ domain: "performance.example" });
          const view = new URLSearchParams(location.search).get("view");
          createRoot(document.querySelector("#root")).render(<AuthProvider>{
            view === "domain" ? <DomainAnalyticsPage domain="reconcile.example" onBack={() => {}} />
              : view === "reports" ? <ReportsPage domains={domains} /> : <AnalyticsPage domains={domains} />
          }</AuthProvider>);
        `;
      },
    }],
  });
  let browser;
  try {
    await server.listen();
    const { port } = server.httpServer.address();
    const origin = `http://127.0.0.1:${port}`;
    browser = await chromium.launch({ executablePath: process.env.CHROME_EXECUTABLE, headless: true });
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const failures = [];
    page.on("pageerror", error => failures.push(error.message));
    await page.clock.setFixedTime(new Date("2026-11-25T12:00:00Z"));
    await page.route("**/*", async route => {
      const url = new URL(route.request().url());
      if (url.origin !== origin) return route.abort();
      if (!url.pathname.startsWith("/api/")) return route.continue();
      if (url.pathname === "/api/sla" || url.pathname === "/api/sla/reconcile.example" || url.pathname === "/api/report/sla/pdf") {
        assert.equal(url.searchParams.get("year"), "2026");
        assert.equal(url.searchParams.get("month"), "11");
      }
      if (url.pathname === "/api/sla") return route.fulfill({ json: list });
      if (url.pathname === "/api/sla/reconcile.example") return route.fulfill({ json: report });
      if (url.pathname === "/api/report/performance/pdf") {
        assert.equal(url.searchParams.get("domain"), "performance.example");
        assert.equal(url.searchParams.get("year"), "2026");
        assert.equal(url.searchParams.get("month"), "11");
        return route.fulfill({ contentType: "application/pdf", body: performancePdf });
      }
      if (url.pathname === "/api/report/sla/pdf") {
        const view = new URL(route.request().headers().referer).searchParams.get("view");
        assert.equal(url.searchParams.get("domain"), view === "domain" ? "reconcile.example" : null);
        return route.fulfill({ contentType: "application/pdf", body: view === "domain" ? domainPdf : pdf });
      }
      if (url.pathname.includes("/aggregated")) {
        return route.fulfill({ json: { buckets: [], completeness: "complete", quality_reasons: [] } });
      }
      return route.fulfill({ status: 404, json: { code: "FIXTURE_ROUTE", detail: "Outside SLA fixture scope" } });
    });

    const format = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 4 });
    await page.goto(origin + "/__phase5");
    const main = page.getByRole("row").filter({ has: page.getByRole("button", { name: "reconcile.example", exact: true }) });
    for (const text of [format.format(report.availability_time_pct) + "%", format.format(report.coverage_pct) + "%",
      format.format(report.mttr_secs) + " s", format.format(report.mtta_secs) + " s", format.format(report.p95_latency_ms)]) {
      await main.getByText(text, { exact: true }).first().waitFor();
    }
    const empty = page.getByRole("row").filter({ has: page.getByRole("button", { name: "no-observations.example", exact: true }) });
    await empty.getByText("Tanpa data 720 s", { exact: true }).waitFor();
    await empty.getByText("Tidak ada data", { exact: true }).first().waitFor();

    await page.goto(origin + "/__phase5?view=domain");
    const metrics = page.locator('dl[aria-label="Metrik SLA dan performa"]');
    await metrics.getByText(format.format(report.mttr_secs) + " s", { exact: true }).waitFor();
    await metrics.getByText(format.format(report.availability_time_pct) + "%", { exact: true }).waitFor();
    const legacy = page.getByRole("row").filter({ hasText: "50 s" }).filter({ hasText: "Belum diketahui" });
    await legacy.first().waitFor();
    await page.getByText("Tanpa acknowledge pada periode ini", { exact: true }).waitFor();
    const [download] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("button", { name: "Unduh laporan PDF" }).click(),
    ]);
    assert.deepEqual(await readFile(await download.path()), domainPdf);
    await page.goto(origin + "/__phase5?view=reports");
    const [reportsDownload] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("button", { name: "Unduh PDF SLA", exact: true }).click(),
    ]);
    assert.deepEqual(await readFile(await reportsDownload.path()), pdf);
    const performance = page.getByRole("button", { name: "Unduh PDF Performa", exact: true });
    assert.equal(await performance.isDisabled(), true);
    await page.getByRole("combobox", { name: /Domain laporan/ }).click();
    await page.getByRole("option", { name: "performance.example", exact: true }).click();
    const [file] = await Promise.all([page.waitForEvent("download"), performance.click()]);
    assert.equal(file.suggestedFilename(), "AppMon-Performa.pdf");
    assert.deepEqual(await readFile(await file.path()), performancePdf);
    assert.deepEqual(failures, []);
    console.log("Browser SLA: list and domain precision, empty data, legacy/runtime incidents, and SLA and performance downloads verified.");
  } finally {
    if (browser) await browser.close();
    await server.close();
  }
}

verify(process.argv[2]).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
