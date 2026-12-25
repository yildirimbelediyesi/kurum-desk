<template>
  <main class="login-container">
    <section class="login-card">
      <header>
        <img class="brand-mark" :src="logo" alt="">
        <strong>{{ site.siteName }}</strong>
        <el-button text @click="setLocale(locale === 'tr-TR' ? 'en-US' : 'tr-TR')">{{ locale === 'tr-TR' ? 'English' : 'Türkçe' }}</el-button>
      </header>
      <h1>{{ challenge ? t('ops.secondStep') : t('login.title') }}</h1>
      <p v-if="challenge">{{ t('ops.enterAuthenticator', { name: form.username }) }}</p>
      <template v-if="sso && !local">
        <el-alert v-if="problem" type="error" :closable="false" show-icon :title="problem" />
        <el-button class="sso" type="primary" size="large" :loading="busy" @click="signInWithSSO">{{ t('login.sso') }}</el-button>
        <el-button text class="sso" :disabled="busy" @click="showLocal(true)">{{ t('login.localAccount') }}</el-button>
      </template>
      <el-form v-else-if="ready" label-position="top" :disabled="busy" @submit.prevent="submit">
        <template v-if="!challenge">
          <el-form-item :label="t('login.username')">
            <el-input v-model.trim="form.username" autocomplete="username" name="username" :prefix-icon="User" autofocus />
          </el-form-item>
          <el-form-item :label="t('login.password')">
            <el-input v-model="form.password" autocomplete="current-password" name="password" type="password" show-password :prefix-icon="Lock" />
          </el-form-item>
        </template>
        <el-form-item v-else :label="t('login.totpRequired')">
          <el-input ref="otpInput" v-model.trim="form.code" inputmode="numeric" maxlength="6" autocomplete="one-time-code"
            :prefix-icon="Key" :placeholder="t('login.totpPlaceholder')" />
        </el-form-item>
        <el-alert v-if="problem" type="error" :closable="false" show-icon :title="problem" />
        <el-button type="primary" native-type="submit" size="large" :loading="busy">
          {{ challenge ? t('ops.verify') : t('login.loginBtn') }}
        </el-button>
      </el-form>
      <el-button v-if="challenge" text :disabled="busy" @click="reset">{{ t('ops.changeAccount') }}</el-button>
      <el-button v-else-if="sso && local" text :disabled="busy" @click="showLocal(false)">{{ t('login.backToSso') }}</el-button>
      <el-button v-else-if="ready && !sso" text :disabled="busy" @click="clearAdmin">{{ t('ops.clearAdmin') }}</el-button>
    </section>
  </main>
</template>

<script setup>
import logo from '../assets/logo.svg'
import { reactive, ref, nextTick, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { User, Lock, Key } from '@element-plus/icons-vue'
import { ElMessage } from 'element-plus'
import { login, loginWithSSO, loginWithTotp, removeToken } from '../api/auth.js'
import { getSSO, startSSO, takeSSOReply } from '../api/sso.js'
import { setLocale } from '../i18n'
import { useSettingsStore } from '../stores/settings.js'

const site = useSettingsStore()
const { t, locale } = useI18n()
const router = useRouter()
const form = reactive({ username: '', password: '', code: '' })
const busy = ref(false)
const challenge = ref(false)
const otpInput = ref()
const problem = ref('')
let ticket = ''
const sso = ref(null) // null = local accounts only
const local = ref(false)
const ready = ref(false)

function showLocal(value) {
  reset()
  local.value = value
}
async function signInWithSSO() {
  if (busy.value) return
  busy.value = true
  problem.value = ''
  try { await startSSO(sso.value) } // leaves the page
  catch {
    problem.value = t('login.ssoFailed')
    busy.value = false
  }
}
async function finishSSO(reply) {
  if (reply.error) {
    if (reply.error === 'expired') problem.value = t('login.ssoExpired')
    return
  }
  busy.value = true
  try {
    await loginWithSSO(reply)
    await router.replace('/home')
  } catch (e) {
    problem.value = t(e.code === 'SSO_NOT_ALLOWED' ? 'login.ssoNotAllowed' : e.code === 'ACCOUNT_DISABLED' ? 'login.ssoDisabled'
      : e.status === 503 ? 'login.ssoUnavailable' : 'login.ssoFailed')
  } finally { busy.value = false }
}
onMounted(async () => {
  const reply = takeSSOReply()
  sso.value = await getSSO()
  ready.value = true
  if (reply) await finishSSO(reply)
})

function reset() {
  challenge.value = false
  form.code = form.password = ticket = problem.value = ''
}
function clearAdmin() {
  // Same-origin public WebClient and trusted credentials must remain untouched.
  removeToken()
  reset()
  form.username = ''
  ElMessage.success(t('ops.clearedAdmin'))
}
async function submit() {
  if (busy.value) return
  problem.value = ''
  if (!form.username || !form.password) {
    problem.value = t(!form.username ? 'login.userRequired' : 'login.passRequired')
    return
  }
  if (challenge.value && !/^\d{6}$/.test(form.code)) {
    problem.value = t('login.totpInvalid')
    return
  }
  busy.value = true
  try {
    if (challenge.value && ticket) {
      const once = ticket
      ticket = '' // The server consumes pre_token even when TOTP validation fails.
      await loginWithTotp(once, form.code)
    } else {
      await login(form.username, form.password, form.code || undefined)
    }
    reset()
    await router.replace('/home')
  } catch (e) {
    if (e.code === 'TOTP_REQUIRED') {
      challenge.value = true
      ticket = e.preToken || ''
    } else {
      problem.value = e.status === 401 ? t(challenge.value ? 'login.totpInvalid' : 'login.loginFailed') : e.message
    }
    form.code = ''
  } finally {
    busy.value = false
    await nextTick()
    otpInput.value?.focus()
  }
}
</script>

<style scoped>
.login-container { min-height:100%; height:100dvh; display:grid; place-items:center; padding:16px; box-sizing:border-box; overflow:auto; background:linear-gradient(120deg,#e8eef8,#f7f9fc 55%,#dff3f4) }
.login-card { box-sizing:border-box; width:min(100%,406px); padding:clamp(22px,5vw,34px); border:1px solid var(--line); background:#fff; border-radius:16px; box-shadow:0 16px 48px #263e6310 }
header { display:flex; align-items:center; gap:10px; color:var(--ink); font-weight:600; font-size:18px }
header strong { overflow-wrap:anywhere; min-width:0 }
header .el-button { margin-left:auto }
h1 { margin:26px 0 20px; font-size:23px }
p { color:var(--muted); overflow-wrap:anywhere }
.login-card > .sso { margin:6px 0 0 }
.login-card > .sso.el-button--primary { color:#fff }
form .el-button { margin:6px 0 0; width:100% }
.el-alert { margin-bottom:14px }
.login-card > .el-button { width:100%; margin:14px 0 0; color:var(--muted) }
</style>
