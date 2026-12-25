import { test } from 'node:test'
import assert from 'node:assert/strict'
import { withAdmin } from './admin-browser.mjs'
import { computerState, defender, bytes } from '../src/utils/health.js'
import { tr, en, zh } from '../src/i18n/health.js'

const now = Math.floor(Date.now() / 1000)
const pc = (i, extra) => ({ cihaz:String(i).padStart(24, '0'), host_name:'FEN-PC0' + i, isletim:'Windows 11', surum:'0.1.0', son_gorulme:now - 60,
  dakika:400, zorlanan:0, cpu:12, ram:40, ram_toplam:8e9, disk:50, uyari:0, incele:0, defender:'{"calisiyor":true,"gercek_zamanli":true}', device_id:'', ...extra })
const list = [pc(1), pc(2, { uyari:1, device_id:'123456789' }), pc(3, { zorlanan:45 }), pc(4, { son_gorulme:now - 86400 })]
const event = { tur:'yayilma', program:'ornek.exe', yol:'C:\\Temp\\ornek.exe', imzalayan:'', onem:2, zaman:now - 500, ayrinti:'{"ic_adres":30}', ust_program:'' }
const detail = { bilgisayar:list[1], adim:600, olaylar:[event, { ...event, tur:'baslangic_eklendi', onem:2, yol:'%USERPROFILE%\\AppData\\X\\ABCDEFGHIJKLM\\a.exe', ayrinti:'{"ad":"<img src=x onerror=alert(1)>"}' }],
  seri:Array.from({ length:40 }, (_, i) => ({ t:now - (40 - i) * 600, cpu:20 + i, ram:50, disk_bekleme:1, alinan:i * 1e6, gonderilen:2e5, gecit:i % 2 ? null : 1, dns:2, sunucu:3, zorlanan:0, dakika:10 })),
  programlar:[{ program:'chrome.exe', cpu_ort:3.2, cpu_enb:40, ram_enb:2e9, disk:5e6, internet:8e8, kurum_ici:0, dakika:300 }],
  eklentiler:[{ tarayici:'Chrome', ad:'Örnek Eklenti', eklenti_id:'x', surum:'1.0', izinler:[], tum_siteler:1, magazadan:0 }] }

test('health states and texts', () => {
  assert.deepEqual(list.map(c => computerState(c)), ['good', 'danger', 'warning', 'silent'])
  assert.equal(defender({ defender:'' }), null)
  assert.equal(computerState(pc(5, { defender:'{"calisiyor":true,"gercek_zamanli":false}' })), 'warning')
  assert.equal(bytes(1536, 'en-US'), '2 KB')
  for (const other of [en, zh]) {
    assert.deepEqual(Object.keys(other).sort(), Object.keys(tr).sort())
    assert.deepEqual(Object.keys(other.types).sort(), Object.keys(tr.types).sort())
  }
})

test('computer health list, alerts and detail', async () => {
  await withAdmin(async ({ page, errors, origin, visit, shot }) => {
    const asked = []
    await page.route('**/v1/admin/monitoring/**', route => {
      const path = new URL(route.request().url()).pathname
      asked.push(route.request().url())
      if (path.endsWith('/computers')) return route.fulfill({ json:{ items:list } })
      if (path.endsWith('/events')) return route.fulfill({ json:{ items:[{ ...event, bilgisayar:12, ornek:[[list[1].cihaz, 'FEN-PC02']] }] } })
      return route.fulfill({ json:detail })
    })
    await visit('health')
    await page.getByText('FEN-PC01').waitFor()
    assert.equal(await page.locator('tbody tr').count(), 4)
    assert.match(await page.locator('tbody tr').first().innerText(), /FEN-PC02/) // most urgent first
    await shot('saglik-liste')
    await page.getByText('Bakılması gerekenler').click()
    assert.equal(await page.locator('tbody tr').count(), 3)
    await page.getByPlaceholder('Bilgisayar adı ara').fill('pc03')
    assert.equal(await page.locator('tbody tr').count(), 1)
    await page.locator('.tools').getByText('Güvenlik uyarıları').click()
    await page.getByText('+11 bilgisayar').waitFor()
    await page.getByRole('link', { name:'FEN-PC02' }).click()
    await page.getByRole('heading', { name:'FEN-PC02' }).waitFor()
    await page.getByText('Kısa sürede 30 iç adrese').waitFor()
    await page.getByText('Rastgele adlı klasörden').waitFor()
    await page.getByText('Mağaza dışından').waitFor()
    assert.equal(await page.locator('.health-chart canvas').count(), 4)
    assert.equal(await page.locator('.health-event img').count(), 0)
    await page.waitForTimeout(400)
    await shot('saglik-ayrinti')
    await page.locator('.hours').click()
    await page.getByRole('option', { name:'Son 7 gün' }).click()
    await page.waitForTimeout(300)
    assert.ok(asked.at(-1).endsWith('hours=168'))
    await page.unroute('**/v1/admin/monitoring/**')
    await page.route('**/v1/admin/monitoring/**', route => route.fulfill({ status:503, json:{ code:'MONITORING_DISABLED' } }))
    await page.goto(origin + '/admin/#/health')
    await page.getByText('henüz açılmamış').waitFor()
    assert.deepEqual(errors, [])
    await page.setViewportSize({ width:390, height:800 })
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  }, 'tr-TR')
})
