const assert = require('node:assert/strict');
const { createHash, X509Certificate } = require('node:crypto');
const { readFile } = require('node:fs/promises');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright-core');

async function check({ origin, certificate, username, password, code }) {
  const publicKey = new X509Certificate(await readFile(certificate)).publicKey;
  const pin = createHash('sha256').update(publicKey.export({ type: 'spki', format: 'der' })).digest('base64');
  const browser = await chromium.launch({
    executablePath: process.env.CHROME_EXECUTABLE,
    args: [
      `--ignore-certificate-errors-spki-list=${pin}`,
      `--host-resolver-rules=MAP ${new URL(origin).hostname} 127.0.0.1`,
      '--no-proxy-server',
    ],
  });
  try {
    const page = await browser.newPage({ acceptDownloads: true });
    page.setDefaultTimeout(12000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(() => {
      window.cspViolations = [];
      document.addEventListener('securitypolicyviolation', event => {
        window.cspViolations.push(event.effectiveDirective);
      });
    });
    const permittedFontStylesheets = new Set();
    await page.route('https://fonts.googleapis.com/**', route => {
      permittedFontStylesheets.add(route.request().url());
      return route.fulfill({ status: 200, contentType: 'text/css', body: '' });
    });
    const home = await page.goto(origin, { waitUntil: 'networkidle' });
    assert.equal(home.headers()['strict-transport-security'], 'max-age=300');
    assert(permittedFontStylesheets.size > 0, 'CSP prevented existing external font stylesheets');
    assert.equal(await page.locator('html').evaluate(node => getComputedStyle(node).colorScheme), 'dark');

    await page.getByLabel('Username', { exact: true }).fill(username);
    await page.getByLabel('Password', { exact: true }).fill(password);
    const signIn = page.getByRole('button', { name: 'Masuk', exact: true });
    await signIn.click();
    await page.getByLabel('Kode autentikator atau kode pemulihan').fill(code);
    const login = page.waitForResponse(response => response.url().endsWith('/api/auth/login'));
    await signIn.click();
    assert.equal((await login).status(), 200);
    const stream = page.waitForResponse(response => response.url().endsWith('/api/monitor/results/events'));
    await page.getByRole('button', { name: 'Saya sudah menyimpan kode' }).click();
    assert.equal((await stream).headers()['content-type'], 'text/event-stream');

    await page.getByRole('button', { name: 'Laporan PDF', exact: true }).click();
    const downloadPromise = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Unduh PDF Monitoring', exact: true }).click();
    const download = await downloadPromise;
    const pdf = await readFile(await download.path());
    assert.equal(pdf.subarray(0, 4).toString(), '%PDF');
    assert.deepEqual(await page.evaluate(() => window.cspViolations), []);
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ browser_mfa: true, ui_sse: true, pdf_download: true, csp_violations: 0 }));
  } finally {
    await browser.close();
  }
}

(async () => {
  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(chunk);
  await check(JSON.parse(Buffer.concat(chunks).toString()));
})().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
