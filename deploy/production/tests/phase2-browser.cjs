const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright-core');

async function check({ origin, password, totp }) {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_EXECUTABLE, headless: true });
  const errors = [];
  const path = suffix => new URL('/api' + suffix, origin).href;
  async function open() {
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(12000);
    page.on('pageerror', error => errors.push(error.message));
    await page.route('https://fonts.googleapis.com/**', route =>
      route.fulfill({ contentType: 'text/css', body: '' }));
    await page.goto(origin);
    return page;
  }

  function submit(page) {
    const login = page.waitForResponse(response =>
      response.url() === path('/auth/login') && response.request().method() === 'POST');
    return Promise.all([login, page.getByRole('button', { name: 'Masuk', exact: true }).click()])
      .then(([response]) => response);
  }

  async function signIn(page, username, mfa) {
    await page.getByLabel('Username', { exact: true }).fill(username);
    await page.locator('#login-password').fill(password);
    let response = await submit(page);
    if (mfa) {
      assert.equal(response.status(), 403);
      assert.equal((await response.json()).code, 'MFA_CODE_REQUIRED');
      await page.getByLabel('Kode autentikator atau kode pemulihan').fill(mfa);
      response = await submit(page);
    }
    assert.equal(response.status(), 200);
    const session = await response.json();
    if (session.recovery_codes?.length) {
      await page.getByRole('heading', { name: 'Simpan kode pemulihan MFA' }).waitFor();
      await page.getByRole('button', { name: 'Saya sudah menyimpan kode' }).click();
    }
    await page.getByRole('heading', { name: 'Dashboard', exact: true }).waitFor();
    return session;
  }

  async function menus(page, admin) {
    for (const name of ['Konfigurasi global', 'Manajemen pengguna', 'Backup & pemulihan']) {
      assert.equal(await page.getByRole('button', { name, exact: true }).count(), Number(admin), name);
    }
    await page.getByRole('button', { name: 'Cari domain, tag, atau insiden', exact: true }).click();
    const palette = page.getByRole('dialog', { name: 'Pencarian global', exact: true });
    for (const name of ['Konfigurasi global', 'Tambah domain', 'Backup dan pemulihan']) {
      assert.equal(await palette.getByRole('option', { name }).count(), Number(admin), name);
    }
    await palette.getByRole('button', { name: 'Tutup pencarian' }).click();
    const nav = page.getByRole('navigation', { name: 'Navigasi utama' });
    await nav.getByRole('button', { name: 'Manajemen Domain', exact: true }).click();
    await page.getByRole('heading', { name: 'Manajemen Domain', exact: true }).waitFor();
    assert.equal((await page.getByRole('button', { name: /Tambah Domain/ }).count()) > 0, admin);
    await nav.getByRole('button', { name: 'Security scan', exact: true }).click();
    await page.getByRole('heading', { name: /Security scan/i }).waitFor();
    assert.equal(await page.getByRole('button', { name: 'Scan semua' }).count(), Number(admin));
  }

  const authorization = token => ({ Authorization: 'Bearer ' + token });
  try {
    const operator = await open();
    const operatorSession = await signIn(operator, 'phase2-operator');
    assert.equal(operatorSession.role, 'user');
    await menus(operator, false);
    const headers = authorization(operatorSession.access_token);
    assert.equal((await operator.request.get(path('/history?limit=1'), { headers })).status(), 200);
    for (const endpoint of ['/auth/users', '/backup']) {
      const denied = await operator.request.get(path(endpoint), { headers });
      assert.equal(denied.status(), 403);
    }
    const deniedWrite = await operator.request.post(path('/monitor/domains'), {
      headers, data: { domains: ['blocked-phase2.invalid'] },
    });
    assert.equal(deniedWrite.status(), 403);

    const admin = await open();
    const session = await signIn(admin, 'admin', totp);
    assert.equal(session.role, 'admin');
    assert.equal(session.recovery_codes.length, 8);
    await menus(admin, true);
    const [parallelCode, stepUpCode, recoveryCode] = session.recovery_codes;
    const loginRecovery = code => admin.request.post(path('/auth/login'), {
      data: { username: 'admin', password, mfa_code: code },
    });
    const parallel = await loginRecovery(parallelCode);
    assert.equal(parallel.status(), 200);
    const secondToken = (await parallel.json()).access_token;
    const adminHeaders = authorization(session.access_token);
    assert.equal((await admin.request.get(path('/auth/users'), { headers: adminHeaders })).status(), 200);

    await admin.getByRole('button', { name: 'Sesi dan riwayat login' }).click();
    await admin.getByRole('heading', { name: 'Sesi aktif', exact: true }).waitFor();
    await admin.getByRole('heading', { name: 'Riwayat login', exact: true }).waitFor();
    const sessions = await (await admin.request.get(path('/auth/sessions'), { headers: adminHeaders })).json();
    assert.equal(sessions.active.length, 2);
    await admin.getByRole('button', { name: 'Keluar dari semua perangkat' }).click();
    await admin.getByRole('button', { name: 'Cabut semua sesi' }).click();

    const challenge = admin.getByRole('dialog', { name: 'Konfirmasi identitas' });
    await challenge.getByLabel('Kata sandi').fill('invalid-fixture-password');
    await challenge.getByLabel('Kode autentikator atau pemulihan').fill(stepUpCode);
    await challenge.getByRole('button', { name: 'Konfirmasi', exact: true }).click();
    await challenge.getByRole('alert').waitFor();
    assert.equal((await admin.request.get(path('/auth/me'), { headers: adminHeaders })).status(), 200);
    await challenge.getByLabel('Kata sandi').fill(password);
    await challenge.getByLabel('Kode autentikator atau pemulihan').fill(stepUpCode);
    await challenge.getByRole('button', { name: 'Konfirmasi', exact: true }).click();
    await admin.getByText('Seluruh sesi akun telah dicabut. Silakan masuk kembali.').waitFor();
    for (const token of [session.access_token, secondToken]) {
      assert.equal((await admin.request.get(path('/auth/me'), {
        headers: authorization(token),
      })).status(), 401);
    }
    assert.equal((await operator.request.get(path('/auth/me'), { headers })).status(), 200);

    await signIn(admin, 'admin', recoveryCode);
    const replay = await loginRecovery(recoveryCode);
    assert.equal(replay.status(), 403);
    assert.equal((await replay.json()).code, 'MFA_CODE_INVALID');
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ ui_and_api_roles: true, revoke_all_sessions: true,
      invalid_step_up_rejected: true, other_account_still_active: true, mfa_one_time_recovery: true }));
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
