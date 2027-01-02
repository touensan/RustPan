<template>
  <AuthShell split :title="title" :loading="exchanging">
      <nav v-if="config?.auth.enabled && config.auth.allowRegister && config.auth.mode !== 'oauth_only'" class="wy-seg auth-switch" aria-label="登录或注册"><router-link class="is-active" to="/login" aria-current="page">登录</router-link><router-link to="/register">注册</router-link></nav>
      <h1 class="auth-title">登录你的网盘</h1><p class="auth-subtitle">使用账号或已验证邮箱登录</p>
      <el-alert v-if="error" class="auth-notice" :title="error" type="error" :closable="false" show-icon />
      <el-alert v-if="config && !config.auth.enabled && !operatorMode" class="auth-notice" title="当前暂未开放用户登录" type="info" :closable="false" />
      <el-form v-if="passwordVisible" ref="formRef" :model="form" :rules="rules" label-position="top" @submit.prevent="submit">
        <el-form-item prop="username" label="账号或邮箱"><el-input v-model="form.username" name="rustpan-account" placeholder="账号或已验证邮箱" size="large" autocomplete="off" inputmode="text" autocapitalize="none" autocorrect="off" :spellcheck="false" maxlength="191" /></el-form-item>
        <el-form-item prop="password" label="密码"><el-input v-model="form.password" type="password" show-password placeholder="请输入密码" size="large" autocomplete="current-password" @keyup.enter="submit" /></el-form-item>
        <el-form-item v-if="captchaEnabled" prop="code" label="图形验证码"><div class="captcha-row"><el-input v-model="form.code" name="rustpan-captcha" placeholder="5 分钟内有效" size="large" autocomplete="off" inputmode="text" autocapitalize="characters" autocorrect="off" :spellcheck="false" maxlength="8" @keyup.enter="submit" /><button class="captcha-button" type="button" aria-label="刷新图形验证码" title="点击换一张；每张验证码只能使用一次" @click="refreshCaptcha"><img v-if="captcha" :src="captcha" alt="图形验证码，点击刷新" /><span v-else>点击获取</span></button></div><p class="captcha-hint">5 分钟内有效，每次登录后会自动换一张。</p></el-form-item>
        <div class="auth-options"><el-checkbox v-model="form.rememberMe">保持登录并记住账号</el-checkbox><router-link v-if="!operatorMode && config?.auth.mode !== 'oauth_only'" to="/reset-password">忘记密码</router-link></div>
        <el-button class="auth-submit" type="primary" size="large" :loading="loading" @click="submit">{{ loading ? '登录中…' : '登录' }}</el-button>
      </el-form>
      <template v-if="config?.auth.enabled && config.auth.mode !== 'email_only' && (config.auth.qqEnabled || config.auth.wxEnabled)">
        <el-divider>快捷登录</el-divider>
        <div class="oauth-buttons"><el-button v-if="config.auth.qqEnabled" :loading="oauthBusy === 'qq'" :disabled="!!oauthBusy && oauthBusy !== 'qq'" @click="oauth('qq')">QQ 登录</el-button><el-button v-if="config.auth.wxEnabled" :loading="oauthBusy === 'wx'" :disabled="!!oauthBusy && oauthBusy !== 'wx'" @click="oauth('wx')">微信登录</el-button></div>
      </template>
      <div class="auth-links"><el-button v-if="config?.auth.mode === 'oauth_only' || !config?.auth.enabled" link @click="operatorMode = !operatorMode">{{ operatorMode ? '返回用户登录' : '管理员登录' }}</el-button></div>
  </AuthShell>
</template>

<script setup lang="ts">
import AuthShell from '@/components/AuthShell.vue'
import { computed, onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { type FormInstance, type FormRules } from 'element-plus'
import Cookies from 'js-cookie'
import { getCodeImg } from '@/api/login'
import { exchangeOAuth, getPublicPanConfig, safeAccountRedirect, startOAuth, type PublicPanConfig } from '@/api/pan-account'
import useUserStore from '@/store/modules/user'

const route = useRoute(), router = useRouter(), user = useUserStore()
const formRef = ref<FormInstance>()
const form = reactive({ username: Cookies.get('username') || '', password: '', code: '', uuid: '', rememberMe: Cookies.get('rememberMe') === 'true' })
const config = ref<PublicPanConfig | null>(null)
const captcha = ref(''), captchaEnabled = ref(true), loading = ref(false), exchanging = ref(false), error = ref(''), operatorMode = ref(false), oauthBusy = ref('')
const title = computed(() => (config.value?.site.title || '白云Rust外链网盘').split(/\s+[-–—|]\s+/)[0])
const passwordVisible = computed(() => operatorMode.value || !config.value || (config.value.auth.enabled && config.value.auth.mode !== 'oauth_only'))
const rules: FormRules = { username: [{ required: true, message: '请输入账号或邮箱', trigger: 'blur' }], password: [{ required: true, message: '请输入密码', trigger: 'blur' }], code: [{ validator: (_rule, value, done) => done(captchaEnabled.value && !value ? new Error('请输入图形验证码') : undefined), trigger: 'blur' }] }
Cookies.remove('password')

async function refreshCaptcha() {
  try { const result = await getCodeImg(); captchaEnabled.value = result.captchaEnabled !== false; captcha.value = result.img ? `data:image/png;base64,${result.img}` : ''; form.uuid = result.uuid || ''; form.code = '' }
  catch { error.value = '验证码加载失败，请点击重新获取' }
}
async function submit() {
  if (loading.value || !await formRef.value?.validate().catch(() => false)) return
  loading.value = true; error.value = ''
  try {
    await user.login(form)
    if (form.rememberMe) { Cookies.set('username', form.username, { expires: 30, sameSite: 'lax' }); Cookies.set('rememberMe', 'true', { expires: 30, sameSite: 'lax' }) }
    else { Cookies.remove('username'); Cookies.remove('rememberMe') }
    form.password = ''
    await router.replace(safeAccountRedirect(route.query.redirect))
  } catch (cause) {
    const reason = cause instanceof Error ? cause.message : '登录未成功，请核对账号与验证码'
    await refreshCaptcha()
    error.value = `${reason}。本次验证码已失效，已为你刷新。`
  }
  finally { loading.value = false }
}
async function oauth(provider: 'qq' | 'wx') {
  oauthBusy.value = provider; error.value = ''
  try { const result = await startOAuth(provider); location.assign(result.url) }
  catch (cause) { error.value = cause instanceof Error ? cause.message : '快捷登录暂不可用'; oauthBusy.value = '' }
}
onMounted(async () => {
  const oauthCode = typeof route.query.oauthCode === 'string' ? route.query.oauthCode : ''
  if (oauthCode) {
    exchanging.value = true
    const query = { ...route.query }; delete query.oauthCode
    await router.replace({ path: '/login', query })
    try { const result = await exchangeOAuth(oauthCode); user.acceptToken(result.token || ''); await router.replace(safeAccountRedirect(query.redirect)) }
    catch (cause) { error.value = cause instanceof Error ? cause.message : '快捷登录已失效，请重新尝试' }
    finally { exchanging.value = false }
  }
  const results = await Promise.allSettled([getPublicPanConfig(), refreshCaptcha()])
  if (results[0].status === 'fulfilled') config.value = results[0].value
  else error.value = '站点登录配置暂不可用，请稍后刷新'
  if (!oauthCode && route.query.quick === 'qq' && config.value?.auth.qqEnabled) {
    const query = { ...route.query }
    delete query.quick
    await router.replace({ path: '/login', query })
    await oauth('qq')
  }
})
</script>
<style scoped lang="scss" src="../assets/styles/pan-auth.scss"></style>
