<template>
  <AuthShell split :title="title">
      <nav v-if="!resetMode" class="wy-seg auth-switch" aria-label="登录或注册"><router-link to="/login">登录</router-link><router-link class="is-active" to="/register" aria-current="page">注册</router-link></nav>
      <h1 class="auth-title">{{ resetMode ? '找回密码' : '创建白云Rust外链网盘账号' }}</h1><p class="auth-subtitle">{{ resetMode ? '通过已验证邮箱设置新密码' : '验证邮箱后，即可使用你的网盘' }}</p>
      <el-alert v-if="error" class="auth-notice" :title="error" type="error" :closable="false" show-icon />
      <el-alert v-if="!available && config" class="auth-notice" :title="resetMode ? '当前认证模式暂不支持邮箱找回' : '当前暂未开放邮箱注册'" type="info" :closable="false" />
      <el-form v-if="available" ref="formRef" :model="form" :rules="rules" label-position="top" @submit.prevent="submit">
        <el-form-item v-if="!resetMode" prop="username" label="账号"><el-input v-model="form.username" placeholder="3–30 位字母或数字等" maxlength="30" autocomplete="username" /></el-form-item>
        <el-form-item prop="email" label="邮箱"><el-input v-model="form.email" placeholder="用于接收验证码" maxlength="191" type="email" autocomplete="email" /></el-form-item>
        <el-form-item v-if="captchaEnabled" label="图形验证码"><div class="captcha-row"><el-input v-model="form.code" placeholder="先填写图形验证码" maxlength="8" autocomplete="off" /><button class="captcha-button" type="button" aria-label="刷新图形验证码" @click="refreshCaptcha"><img v-if="captcha" :src="captcha" alt="图形验证码，点击刷新" /><span v-else>点击获取</span></button></div></el-form-item>
        <el-form-item prop="emailCode" label="邮箱验证码"><div class="email-code-row"><el-input v-model="form.emailCode" placeholder="邮箱中的 6 位验证码" maxlength="6" inputmode="numeric" autocomplete="one-time-code" /><el-button :disabled="countdown > 0" :loading="sending" @click="sendCode">{{ countdown ? `${countdown} 秒后重发` : '发送验证码' }}</el-button></div></el-form-item>
        <el-form-item prop="password" :label="resetMode ? '新密码' : '密码'"><el-input v-model="form.password" type="password" show-password placeholder="至少 12 个字符" autocomplete="new-password" /></el-form-item>
        <el-form-item prop="confirmPassword" label="确认密码"><el-input v-model="form.confirmPassword" type="password" show-password placeholder="再次输入密码" autocomplete="new-password" @keyup.enter="submit" /></el-form-item>
        <el-button class="auth-submit" size="large" type="primary" :loading="loading" @click="submit">{{ resetMode ? '设置新密码' : '验证并注册' }}</el-button>
      </el-form>
      <p v-if="!resetMode && config?.contact.termsText" class="auth-help">{{ config.contact.termsText }}</p>
      <div class="auth-links"><router-link v-if="resetMode" to="/login">返回登录</router-link><router-link v-else to="/reset-password">找回密码</router-link></div>
  </AuthShell>
</template>

<script setup lang="ts">
import AuthShell from '@/components/AuthShell.vue'
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, type FormInstance, type FormRules } from 'element-plus'
import { getCodeImg } from '@/api/login'
import { getPublicPanConfig, registerPanAccount, resetPanPassword, sendPublicEmailCode, validPassword, type PublicPanConfig } from '@/api/pan-account'
import useUserStore from '@/store/modules/user'

const route = useRoute(), router = useRouter(), user = useUserStore()
const resetMode = computed(() => route.path === '/reset-password')
const config = ref<PublicPanConfig | null>(null)
const title = computed(() => (config.value?.site.title || '白云Rust外链网盘').split(/\s+[-–—|]\s+/)[0])
const available = computed(() => !!config.value?.auth.enabled && config.value.auth.mode !== 'oauth_only' && (resetMode.value || config.value.auth.allowRegister))
const formRef = ref<FormInstance>()
const form = reactive({ username: '', email: '', password: '', confirmPassword: '', emailCode: '', uuid: '', code: '' })
const error = ref(''), captcha = ref(''), captchaEnabled = ref(true), loading = ref(false), sending = ref(false), countdown = ref(0)
const rules: FormRules = {
  username: [{ validator: (_rule, value, done) => done(!resetMode.value && !/^[A-Za-z0-9][A-Za-z0-9_.-]{1,28}[A-Za-z0-9]$/.test(value) ? new Error('账号需为 3–30 位，首尾使用字母或数字') : undefined), trigger: 'blur' }],
  email: [{ required: true, message: '请输入邮箱', trigger: 'blur' }, { type: 'email', message: '请输入有效邮箱', trigger: 'blur' }],
  emailCode: [{ pattern: /^\d{6}$/, required: true, message: '请输入 6 位邮箱验证码', trigger: 'blur' }],
  password: [{ validator: (_rule, value, done) => done(validPassword(value) ? undefined : new Error('密码至少 12 个字符，中文等字符合计不超过 72 字节')), trigger: 'blur' }],
  confirmPassword: [{ validator: (_rule, value, done) => done(value && value === form.password ? undefined : new Error('两次密码输入不一致')), trigger: 'blur' }]
}
let timer: ReturnType<typeof setInterval> | undefined
async function refreshCaptcha() { try { const result = await getCodeImg(); captchaEnabled.value = result.captchaEnabled !== false; captcha.value = result.img ? `data:image/png;base64,${result.img}` : ''; form.uuid = result.uuid || ''; form.code = '' } catch { error.value = '图形验证码加载失败，请重试' } }
async function sendCode() {
  if (sending.value || countdown.value || !await formRef.value?.validateField('email').catch(() => false)) return
  if (captchaEnabled.value && !form.code.trim()) { error.value = '请先填写图形验证码'; return }
  sending.value = true; error.value = ''
  try { const result = await sendPublicEmailCode({ email: form.email.trim(), purpose: resetMode.value ? 'reset' : 'register', uuid: form.uuid, code: form.code }); ElMessage.success(result.msg || '验证码已加入发送队列，请稍后查收'); countdown.value = 60 }
  catch (cause) { error.value = cause instanceof Error ? cause.message : '发送失败，请重试' }
  finally { sending.value = false; await refreshCaptcha() }
}
async function submit() {
  if (loading.value || !await formRef.value?.validate().catch(() => false)) return
  loading.value = true; error.value = ''
  try {
    if (resetMode.value) { await resetPanPassword({ email: form.email.trim(), password: form.password, emailCode: form.emailCode }); form.password = ''; form.confirmPassword = ''; user.clearSession(); ElMessage.success('密码已更新，请使用新密码登录'); await router.replace('/login') }
    else { const result = await registerPanAccount({ username: form.username.trim(), email: form.email.trim(), password: form.password, emailCode: form.emailCode }); user.acceptToken(result.token || ''); form.password = ''; form.confirmPassword = ''; ElMessage.success('邮箱验证成功，欢迎使用白云Rust外链网盘'); await router.replace('/index') }
  } catch (cause) { error.value = cause instanceof Error ? cause.message : '操作未完成，请重试' }
  finally { loading.value = false }
}
watch(resetMode, () => { Object.assign(form, { username: '', email: '', password: '', confirmPassword: '', emailCode: '', code: '', uuid: '' }); error.value = ''; countdown.value = 0; formRef.value?.clearValidate(); void refreshCaptcha() })
onMounted(async () => { timer = setInterval(() => { if (countdown.value > 0) countdown.value-- }, 1000); const results = await Promise.allSettled([getPublicPanConfig(), refreshCaptcha()]); if (results[0].status === 'fulfilled') config.value = results[0].value; else error.value = '注册配置暂不可用，请稍后刷新' })
onBeforeUnmount(() => { if (timer) clearInterval(timer) })
</script>
<style scoped lang="scss" src="../assets/styles/pan-auth.scss"></style>
