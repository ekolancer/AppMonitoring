import { test as base, expect } from '@playwright/test';
import { domain, installFixtures } from './fixtures.mjs';

const button = (page, name) => page.getByRole('button', { name, exact: typeof name === 'string' });
const title = page => page.locator('main h1');
const tabs = page => page.locator('main [data-noc-tabs]').first();

const test = base.extend({
  page: async ({ page }, use) => {
    const failures = await installFixtures(page);
    await use(page);
    expect([...failures]).toEqual([]);
  },
});

test.beforeEach(async ({ page }) => {
  await page.goto('/');
  await expect(page.getByText('Siap', { exact: true })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
});

async function capture(page, name, target) {
  await test.step(name, async () => {
    if (target) {
      await target.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
    }
    await expect(page.getByText('Tampilan gagal dimuat')).toHaveCount(0);
    const extraWidth = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    expect(extraWidth, 'Konten melampaui lebar layar').toBeLessThanOrEqual(1);
    await expect.soft(page).toHaveScreenshot(name + '.png');
  });
}

async function navigate(page, name, heading = name) {
  const menu = button(page, 'Buka navigasi');
  if (await menu.isVisible()) await menu.click();
  await button(page, name).click();
  await expect(title(page)).toHaveText(heading);
}

test('Login', async ({ page }) => {
  await capture(page, 'login');
});

test.describe('Administrator', () => {
  test.beforeEach(async ({ page }) => {
    await page.getByPlaceholder('Nama pengguna').fill('operator');
    await page.getByPlaceholder('Kata sandi').fill('visual-only');
    await button(page, 'Masuk').click();
    await expect(title(page)).toHaveText('Dashboard');
    await expect(page.locator('.dashboard-latency-current')).toHaveText('299,9 ms');
    // Only the measured browser round-trip varies between runs.
    await page.addStyleTag({ content: '.shell-footer-service-meta .shell-footer-meta { visibility:hidden }' });
  });

  test('Layar penuh', async ({ page }) => {
    await button(page, 'Layar penuh').click();
    await expect(button(page, 'Keluar layar penuh')).toBeVisible();
    await capture(page, 'wallboard');
  });

  test('Pencarian global', async ({ page }) => {
    await dialog(page, 'Cari domain, tag, atau insiden', 'search');
  });

  test('Dashboard', async ({ page }) => {
    const chart = page.locator('.dashboard-latency-chart');
    const ticks = chart.locator('svg text').filter({ hasText: /Jan, / });
    await expect(ticks.last()).toBeVisible();
    await expect(ticks.last()).toHaveText('14 Jan, 10.58');
    await capture(page, 'dashboard');
    await capture(page, 'latency', chart);
    const clearance = await ticks.last().evaluate(el =>
      el.closest('svg').getBoundingClientRect().right - el.getBoundingClientRect().right);
    expect(clearance).toBeGreaterThanOrEqual(0);
    for (const [label, id] of [['Kartu','cards'], ['List','list'], ['Tabel','table']]) {
      await button(page, label).click();
      await capture(page, 'dashboard-' + id, button(page, label));
    }
  });

  test('Detail dan analitik domain', async ({ page }) => {
    await button(page, 'Tabel').click();
    await button(page, domain).click();
    await expect(title(page)).toHaveText(domain);
    await capture(page, 'detail');
    const actions = page.locator('.monitoring-actions button');
    const overflow = await actions.evaluateAll(buttons => buttons
      .filter(b => b.scrollWidth > b.clientWidth + 1).map(b => b.textContent));
    expect(overflow).toEqual([]);
    for (const tab of ['Performa','Timeline','Insiden','DNS','SSL','Keamanan','Konfigurasi']) {
      await page.getByRole('tab', { name: tab, exact: true }).click();
      await capture(page, 'detail-' + tab.toLowerCase(), tabs(page));
    }
    await button(page, /^(Buka )?Analitik$/).click();
    await expect(title(page)).toHaveText('Analitik domain');
    await capture(page, 'analytics');
    const inset = await page.locator('.da-header').evaluate(header => {
      const panel = header.getBoundingClientRect();
      return Math.min(...Array.from(header.querySelectorAll('.da-toolbar .da-action'), action => {
        const box = action.getBoundingClientRect();
        return Math.min(box.top - panel.top, panel.right - box.right);
      }));
    });
    expect(inset).toBeGreaterThanOrEqual(8);
  });

  test('Manajemen domain', async ({ page }) => {
    await navigate(page, 'Manajemen domain');
    await capture(page, 'domains');
    await capture(page, 'inventory', button(page, domain));
    await expect(button(page, domain)).toHaveText(domain);
    const clipped = await button(page, domain).evaluate(el =>
      el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1);
    expect(clipped).toBe(false);
    for (const [label,id] of [['Tambah domain','add'], ['Arsip domain','archive']]) {
      await dialog(page, label, id);
    }
  });

  const pages = [
    ['Insiden & alert','incidents',['Status alert','Antrean','Pengiriman','Maintenance']],
    ['SLA & time-series','sla',['Pemulihan','Latensi']],
    ['Laporan PDF','reports'],
    ['Backup & pemulihan','backup',['AppMon Rust','NetWatch']],
    ['Security scan','security'],
    ['WebShield','webshield',['Agent','Temuan','Rules','Blackbox','Laporan']],
    ['Bantuan & panduan','help',[],'Panduan AppMon'],
  ];
  for (const [name, id, sections = [], heading] of pages) {
    test(name, async ({ page }) => {
      await navigate(page, name, heading);
      await capture(page, id);
      for (const section of sections) {
        await button(page, section).click();
        await capture(page, id + '-' + section.toLowerCase().replaceAll(' ', '-'), tabs(page));
      }
    });
  }

  test('Pusat notifikasi', async ({ page }) => {
    await button(page, /Pusat notifikasi ·/).click();
    const heading = page.getByRole('heading', { name: 'Pusat notifikasi' });
    await expect(heading).toBeVisible();
    await capture(page, 'notifications', heading);
  });

  for (const [label,id] of [['Konfigurasi global','settings'],['Manajemen pengguna','users'],['Sesi saya','sessions']]) {
    test(label, async ({ page }) => dialog(page, label, id));
  }
});

async function dialog(page, label, id) {
  await button(page, label).click();
  const modal = page.getByRole('dialog');
  await expect(modal).toBeVisible();
  await capture(page, id);
  const sections = { settings: ['TLS', 'Alert'], sessions: ['Riwayat login'] };
  for (const section of sections[id] || []) {
    await modal.getByRole('tab', { name: section, exact: true }).click();
    await capture(page, id + '-' + section.toLowerCase().replaceAll(' ', '-'));
  }
  await page.keyboard.press('Escape');
  await expect(modal).toBeHidden();
}
