const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright-core');
const assert = require('node:assert/strict');
const { origin, password } = JSON.parse(require('node:fs').readFileSync(0, 'utf8'));

async function measure(browser, build) {
  const page = await browser.newPage({viewport:{width:1440,height:900}});
  page.setDefaultTimeout(10000);
  const ok = new Set(), errors = [], scripts = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('response', r => {
    const path = new URL(r.url()).pathname;
    if (r.ok()) ok.add(path);
    if (path.endsWith('.js')) scripts.push(path);
    if (r.status() >= 400) errors.push([path,r.status()]);
  });
  await page.addInitScript(() => {
    window.metrics = {};
    document.addEventListener('submit', () => { window.metrics.start = performance.now(); }, true);
    function watch(key, selector) {
      function frame() {
        const el = document.querySelector(selector);
        if (!el?.getClientRects().length) return requestAnimationFrame(frame);
        requestAnimationFrame(() => { window.metrics[key] = performance.now(); });
      }
      requestAnimationFrame(frame);
    }
    watch('login','#login-password');
    watch('ready','main [id^="favorite-bench-"]');
  });
  try {
    await page.goto(origin + '/' + build + '.html', {waitUntil:'domcontentloaded'});
    await page.waitForFunction(() => window.metrics.login);
    const loginScripts = scripts.length;
    await page.fill('#login-username','admin');
    await page.fill('#login-password',password);
    await page.getByRole('button',{name:'Masuk',exact:true}).click();
    await page.waitForFunction(() => window.metrics.ready);
    const m = await page.evaluate(() => window.metrics);
    assert.ok(m.start && m.ready > m.start);
    for (const path of ['/api/auth/login','/api/monitor/results/summary','/api/monitor/domains','/api/monitor/status'])
      assert.ok(ok.has(path),path);
    const expected = require('node:fs').readFileSync(process.argv[2] + "/" + build + ".html",'utf8')
      .match(/src="(\/assets\/index-[^"]+\.js)"/)[1];
    assert.ok(scripts.includes(expected),expected);
    assert.deepEqual(errors,[]);
    const timing = await page.evaluate(() => {
      const entries = performance.getEntriesByType('resource');
      const end = test => Math.max(...entries.filter(e => test.test(e.name)).map(e => e.responseEnd)) - window.metrics.start;
      const login = entries.find(e => e.name.endsWith('/api/auth/login'));
      const summary = entries.find(e => e.name.includes('/api/monitor/results/summary'));
      const monitoring = entries.filter(e => e.name.includes('/api/monitor/'));
      if (monitoring.some(e => e.startTime < login.responseEnd)) throw Error('Premature monitoring request');
      return { entry:window.metrics.ready, submit:window.metrics.start,
        authStart:login.requestStart-window.metrics.start,
        monitorStart:summary.startTime-login.responseEnd,
        render:window.metrics.ready-summary.responseEnd, auth:end(/auth\/login$/), data:end(/monitor\/results\/summary/), js:end(/\.js$/) };
    });
    assert.equal(new Set(scripts).size, scripts.length, 'duplicate JS download');
    return {build,...timing,login:m.login,dashboard:m.ready-m.start,loginScripts,scripts:scripts.length,files:scripts};
  } catch(e) {
    console.error(errors, [...ok].slice(-16), (await page.locator('body').innerText()).slice(-240));
    throw e;
  } finally { await page.close(); }
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME_EXECUTABLE,
    args:['--host-resolver-rules=MAP fonts.googleapis.com ~NOTFOUND, MAP fonts.gstatic.com ~NOTFOUND']});
  try {
    console.log(JSON.stringify({chrome:browser.version()}));
    for (let i=0;i<=10;i++) {
      for (const build of i%2 ? ['after','before'] : ['before','after']) {
        // Respect the Nginx login rate (10/minute), including warm-up.
        if (i || build === 'after') await new Promise(resolve => setTimeout(resolve, 6100));
        console.log(JSON.stringify({round:i,...await measure(browser,build)}));
      }
    }
  } finally { await browser.close(); }
})();
