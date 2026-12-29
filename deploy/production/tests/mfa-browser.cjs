const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright-core');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { spawnSync } = require('node:child_process');
const { origin, password } = JSON.parse(fs.readFileSync(0, 'utf8'));
function totp(seed) {
  const code = spawnSync('python3', ['-B', '-c',
    "import sys,runpy;print(runpy.run_path('restore-roundtrip-fixture.py')['fixture_totp'](sys.stdin.read()))"],
    {cwd:__dirname, input:seed, encoding:'utf8'});
  assert.equal(code.status, 0);
  return code.stdout.trim();
}
async function run(browser, username, width) {
  const page = await browser.newPage({viewport:{width, height: width < 500 ? 812 : 900}});
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.setDefaultTimeout(12000);
  await page.route('https://fonts.googleapis.com/**', r => r.fulfill({contentType:'text/css',body:''}));
  await page.goto(origin);
  const button = name => page.getByRole('button',{name,exact:true});
  const sessions = async () => {
    await button('Sesi saya').click();
    await page.getByRole('heading',{name:'Autentikasi dua faktor (MFA)'}).waitFor();
  };
  const login = async code => {
    await page.locator('#login-username').fill(username);
    await page.locator('#login-password').fill(password);
    await button('Masuk').click();
    if (code) {
      await page.locator('#login-mfa-code').fill(code);
      await button('Masuk').click();
    }
    await sessions();
  };
  await login();
  await button('Aktifkan MFA').press('Enter');
  await page.getByLabel('Kata sandi saat ini').fill(password);
  await button('Tampilkan kode QR').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('img',{name:'Kode QR autentikator'}).waitFor();
  const seed = await dialog.locator('code').textContent();
  assert.equal(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1), true);
  if (process.env.MFA_SHOTS) await page.screenshot({path:process.env.MFA_SHOTS+'/'+username+'.png',
    mask:[dialog.locator('code'),dialog.getByRole('img',{name:'Kode QR autentikator'})]});
  await page.getByLabel('Kode 6 digit').fill(totp(seed));
  await button('Verifikasi dan aktifkan').click();
  await page.getByRole('heading',{name:'Simpan kode pemulihan MFA'}).waitFor();
  const codes = await page.locator('main li code').allTextContents();
  assert.equal(codes.length,8);
  await button('Saya sudah menyimpan kode').click();
  await login(codes[0]);
  await button('Nonaktifkan MFA').click();
  await page.getByLabel('Kata sandi saat ini').fill(password);
  await page.getByLabel('Kode autentikator atau pemulihan').fill(codes[1]);
  await button('Konfirmasi nonaktifkan').click();
  await login();
  await button('Aktifkan MFA').waitFor();
  assert.deepEqual(errors,[]);
  await page.close();
  console.log('PASS',username,width,'password, QR, recovery, MFA login, disable, password');
}
(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME_EXECUTABLE,headless:true});
  try { await Promise.all([run(browser,'admin',1440),run(browser,'reader',390)]); }
  finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
