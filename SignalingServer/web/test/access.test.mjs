import { test } from 'node:test'
import assert from 'node:assert/strict'
import { withAdmin, devices } from './admin-browser.mjs'

test('Keycloak sign-in uses PKCE, checks state and never keeps the code', async () => {
  await withAdmin(async ({ page, errors, origin }) => {
    const posted = []
    let asked
    await page.route('**/v1/admin/auth/sso', route => route.fulfill({ json:{ enabled:true, sso:{
      authorization_endpoint:origin + '/fake-keycloak', client_id:'panel', scope:'openid' } } }))
    await page.route('**/fake-keycloak?*', route => {
      asked = new URL(route.request().url()).searchParams
      return route.fulfill({ contentType:'text/html', body:'<h1>keycloak</h1>' })
    })
    await page.route('**/v1/admin/auth/oidc/sessions', route => {
      posted.push(route.request().postDataJSON())
      return posted.length === 1 ? route.fulfill({ status:403, json:{ code:'SSO_NOT_ALLOWED' } })
        : route.fulfill({ json:{ access_token:'a', refresh_token:'r', admin:{ id:4, username:'Ayşe Örnek', role:'technician', sso:true } } })
    })
    await page.goto(origin + '/admin/#/login')
    await page.evaluate(() => localStorage.removeItem('quickdesk_admin_access_token'))
    const begin = async () => {
      await page.goto(origin + '/admin/#/login')
      await page.getByRole('button', { name:'Kurum hesabıyla giriş', exact:true }).click()
      await page.getByText('keycloak').waitFor()
    }

    await page.goto(origin + '/admin/#/login')
    const color = await page.getByRole('button', { name:'Kurum hesabıyla giriş', exact:true }).evaluate(el => getComputedStyle(el).color)
    assert.equal(color, 'rgb(255, 255, 255)')
    await begin()
    assert.equal(asked.get('code_challenge_method'), 'S256')
    assert.equal(asked.get('redirect_uri'), origin + '/admin/')
    assert.ok(asked.get('state').length > 30)

    // A reply this tab did not ask for is dropped before reaching the server.
    await page.goto(origin + '/admin/?code=foreign&state=wrong')
    await page.getByText('Giriş isteğinin süresi dolmuş').waitFor()
    assert.equal(posted.length, 0)

    await begin()
    await page.goto(origin + '/admin/?code=one&state=' + asked.get('state'))
    await page.getByText('giriş yetkisi yok').waitFor()
    assert.equal(posted[0].code, 'one')
    const digest = await page.evaluate(async v => btoa(String.fromCharCode(...new Uint8Array(
      await crypto.subtle.digest('SHA-256', new TextEncoder().encode(v)))))
      .replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', ''), posted[0].code_verifier)
    assert.equal(digest, asked.get('code_challenge'))

    await begin()
    await page.goto(origin + '/admin/?code=two&state=' + asked.get('state'))
    await page.waitForURL('**/#/home')
    assert.ok(!page.url().includes('code='))
    assert.equal(posted.length, 2)
    assert.deepEqual(errors.filter(e => !/403/.test(e)), [])
  }, 'tr-TR')
})

test('a technician sees devices and history only', async () => {
  await withAdmin(async ({ page, origin }) => {
    await page.addInitScript(() => {
      localStorage.setItem('quickdesk_admin_info', JSON.stringify({ id:4, username:'Ayşe Örnek', role:'technician', sso:true }))
    })
    const named = { ...devices[0], device_name:'BIM-PC12', user_id:3, user:{ username:'Ayşe Örnek' } }
    await page.route('**/v1/admin/devices?*', route => route.fulfill({ json:{ items:[named], total:1 } }))
    await page.route('**/v1/admin/devices/*', route => route.fulfill({ json:named }))
    await page.goto(origin + '/admin/#/home')
    await page.reload()
    await page.locator('#admin-nav a').first().waitFor()
    assert.equal(await page.locator('#admin-nav a').count(), 3)
    await page.getByText('Teknisyen').first().waitFor()
    assert.equal(await page.locator('.kpi').count(), 3)
    await page.goto(origin + '/admin/#/settings')
    await page.waitForURL('**/#/home')
    await page.goto(origin + '/admin/#/devices')
    await page.getByText('BIM-PC12 · Ayşe Örnek').first().waitFor()
    assert.equal(await page.locator('.device-table .el-checkbox').count(), 0)
    await page.goto(origin + '/admin/#/devices/' + named.device_id)
    await page.getByRole('heading', { name:'BIM-PC12 · Ayşe Örnek' }).waitFor()
    assert.equal(await page.getByText('Cihazı yönet').count(), 0)
  }, 'tr-TR')
})
