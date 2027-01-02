<template>
  <div class="app-container pan-account" v-loading="loading">
    <div class="page-heading"><div><h1>账户设置</h1><p>管理个人资料、邮箱和登录方式。</p></div><el-button @click="logout">退出登录</el-button></div>
    <el-alert v-if="user.emailBindingRequired" title="请先绑定并验证邮箱" description="完成验证后即可继续使用网盘；邮箱也可用于找回账号。" type="warning" :closable="false" show-icon class="binding-notice" />
    <el-alert v-if="loadError" :title="loadError" type="error" :closable="false" show-icon><el-button link type="primary" @click="load">重新加载</el-button></el-alert>
    <template v-if="profile">
      <div class="account-layout">
      <aside class="list-card identity-card">
        <el-avatar :size="76" :src="user.avatar">{{ profile.nickName?.slice(0, 1) || profile.userName.slice(0, 1) }}</el-avatar>
        <h3>{{ profile.nickName || profile.userName }}</h3><p>@{{ profile.userName }}</p>
        <dl class="kv-list"><div><dt>账号 ID</dt><dd>{{ profile.userId }}</dd></div><div><dt>邮箱</dt><dd>{{ profile.email || '未绑定' }}</dd></div><div><dt>邮箱验证</dt><dd><el-tag size="small" :type="profile.emailVerified === 1 ? 'success' : 'info'">{{ profile.emailVerified === 1 ? '已验证' : '未验证' }}</el-tag></dd></div><div v-for="provider in providers.filter(item => item.enabled || isLinked(item.key))" :key="provider.key"><dt>{{ provider.label }}</dt><dd>{{ isLinked(provider.key) ? '已绑定' : '未绑定' }}</dd></div></dl>
      </aside>
      <el-tabs v-model="activeTab" class="account-tabs">
        <el-tab-pane label="个人资料" name="profile">
          <el-card shadow="never"><el-form label-position="top" class="account-form" @submit.prevent="saveProfile">
            <el-form-item label="用户名"><el-input :model-value="profile.userName" disabled /><div class="form-note">用户名用于登录，昵称用于展示。</div></el-form-item>
            <el-form-item label="昵称"><el-input v-model="editProfile.nickName" maxlength="30" show-word-limit /></el-form-item>
            <el-form-item label="头像"><div class="avatar-editor"><el-avatar :size="64" :src="editProfile.avatar || user.avatar" /><el-button :loading="avatarBusy" @click="avatarInput?.click()">更换头像</el-button><el-button link @click="editProfile.avatar = ''">恢复默认</el-button></div><input ref="avatarInput" type="file" accept="image/jpeg,image/png,image/webp,image/gif" hidden @change="uploadAvatar" /><div class="form-note">支持 JPG、PNG、WebP、GIF，最大 2 MB。</div></el-form-item>
            <el-form-item label="语言"><el-select v-model="editProfile.locale"><el-option label="简体中文" value="zh-CN" /><el-option label="English" value="en-US" /></el-select></el-form-item>
            <el-button type="primary" native-type="submit" :loading="profileBusy">保存资料</el-button>
          </el-form></el-card>
        </el-tab-pane>
        <el-tab-pane label="邮箱验证" name="email">
          <el-card shadow="never"><el-form ref="emailFormRef" :model="emailForm" :rules="emailRules" label-position="top" class="account-form" @submit.prevent="saveEmail">
            <el-form-item label="当前邮箱"><el-input :model-value="profile.email || '尚未绑定邮箱'" disabled /></el-form-item>
            <el-form-item v-if="profile.email" label="当前邮箱验证码" prop="oldCode"><div class="code-row"><el-input v-model="emailForm.oldCode" maxlength="6" inputmode="numeric" autocomplete="one-time-code" placeholder="6 位验证码" /><el-button :loading="oldSending" :disabled="oldSeconds > 0" @click="sendCode('change_old')">{{ oldSeconds ? `${oldSeconds} 秒后重发` : '发送验证码' }}</el-button></div></el-form-item>
            <el-form-item :label="profile.email ? '新邮箱' : '绑定邮箱'" prop="email"><el-input v-model="emailForm.email" type="email" autocomplete="email" placeholder="请输入可接收邮件的邮箱" maxlength="191" /></el-form-item>
            <el-form-item label="新邮箱验证码" prop="newCode"><div class="code-row"><el-input v-model="emailForm.newCode" maxlength="6" inputmode="numeric" autocomplete="one-time-code" placeholder="6 位验证码" /><el-button :loading="newSending" :disabled="newSeconds > 0" @click="sendCode('change_new')">{{ newSeconds ? `${newSeconds} 秒后重发` : '发送验证码' }}</el-button></div></el-form-item>
            <p class="form-note">{{ profile.email ? '需要同时验证当前邮箱与新邮箱，更新后其他设备将退出登录。' : '绑定邮箱后可用邮箱登录和找回密码。' }}</p><el-button type="primary" native-type="submit" :loading="emailBusy">验证并{{ profile.email ? '更换邮箱' : '绑定邮箱' }}</el-button>
          </el-form></el-card>
        </el-tab-pane>
        <el-tab-pane label="登录安全" name="security">
          <el-card shadow="never"><template #header><span>修改密码</span></template><el-form ref="passwordFormRef" :model="passwordForm" :rules="passwordRules" label-position="top" class="account-form" @submit.prevent="savePassword">
            <el-form-item label="当前密码" prop="oldPassword" class="span-all"><el-input v-model="passwordForm.oldPassword" type="password" show-password autocomplete="current-password" /></el-form-item>
            <el-form-item label="新密码" prop="newPassword"><el-input v-model="passwordForm.newPassword" type="password" show-password autocomplete="new-password" /><div class="form-note">至少 12 个字符，最多 72 字节。</div></el-form-item>
            <el-form-item label="确认新密码" prop="confirmation"><el-input v-model="passwordForm.confirmation" type="password" show-password autocomplete="new-password" /></el-form-item>
            <p class="form-note">修改后所有设备需重新登录。使用 QQ 或微信注册、尚未设置密码的账号，可先绑定邮箱，再通过登录页的“找回密码”设置密码。</p><el-button type="primary" native-type="submit" :loading="passwordBusy">更新密码并重新登录</el-button>
          </el-form></el-card>
          <el-card class="oauth-card" shadow="never"><template #header><span>第三方登录</span></template><p class="form-note">将登录渠道绑定到当前账号，不会合并其他账号的文件与身份。</p><div v-for="provider in providers" :key="provider.key" class="provider-row"><div><strong>{{ provider.label }}</strong><p>{{ isLinked(provider.key) ? '已绑定' : provider.enabled ? '尚未绑定' : '站点暂未启用' }}</p></div><el-button v-if="isLinked(provider.key)" :loading="oauthBusy === provider.key" @click="openUnbind(provider.key)">解除绑定</el-button><el-button v-else-if="provider.enabled" :loading="oauthBusy === provider.key" @click="linkOAuth(provider.key)">绑定{{ provider.label }}</el-button></div></el-card>
        </el-tab-pane>
      </el-tabs>
      </div>
    </template>
    <el-dialog v-model="unbindVisible" title="解除第三方登录绑定" width="440px" class="account-dialog" :close-on-click-modal="false">
      <p>解除 {{ unbindProvider === 'qq' ? 'QQ' : '微信' }} 绑定后，该渠道将无法登录当前账号。请保留可用的其他登录方式。</p>
      <el-form label-position="top"><el-form-item label="当前密码（需要确认密码登录时填写）"><el-input v-model="unbindPassword" type="password" show-password autocomplete="current-password" /></el-form-item></el-form>
      <template #footer><el-button @click="closeUnbind">取消</el-button><el-button type="danger" :loading="!!oauthBusy" @click="unlinkOAuth">确认解除</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, type FormInstance, type FormRules } from 'element-plus'
import useUserStore from '@/store/modules/user'
import { bindAccountOAuth, changeAccountEmail, changeAccountPassword, getAccountProfile, getPublicPanConfig, saveAccountProfile, sendAccountEmailCode, unbindAccountOAuth, uploadAccountAvatar, validPassword, type AccountProfile, type PublicPanConfig } from '@/api/pan-account'
const route = useRoute(), router = useRouter(), user = useUserStore()
const profile = ref<AccountProfile>(), site = ref<PublicPanConfig>(), loading = ref(false), loadError = ref('')
const activeTab = ref(user.emailBindingRequired ? 'email' : route.params.activeTab === 'resetPwd' ? 'security' : 'profile')
const editProfile = reactive({ nickName: '', avatar: '', locale: 'zh-CN' })
const profileBusy = ref(false), avatarBusy = ref(false), avatarInput = ref<HTMLInputElement>()
const emailFormRef = ref<FormInstance>(), passwordFormRef = ref<FormInstance>()
const emailForm = reactive({ email: '', oldCode: '', newCode: '' }), emailBusy = ref(false), oldSending = ref(false), newSending = ref(false), oldSeconds = ref(0), newSeconds = ref(0)
const passwordForm = reactive({ oldPassword: '', newPassword: '', confirmation: '' }), passwordBusy = ref(false)
const emailRules: FormRules = { email: [{ required: true, message: '请输入邮箱', trigger: 'blur' }, { type: 'email', message: '请输入有效邮箱', trigger: 'blur' }], oldCode: [{ pattern: /^\d{6}$/, required: true, message: '请输入当前邮箱的 6 位验证码', trigger: 'blur' }], newCode: [{ pattern: /^\d{6}$/, required: true, message: '请输入新邮箱的 6 位验证码', trigger: 'blur' }] }
const passwordRules: FormRules = { oldPassword: [{ required: true, message: '请输入当前密码', trigger: 'blur' }], newPassword: [{ validator: (_rule, value, callback) => validPassword(value || '') ? callback() : callback(new Error('密码至少 12 个字符，最多 72 字节')), trigger: 'blur' }], confirmation: [{ validator: (_rule, value, callback) => value && value === passwordForm.newPassword ? callback() : callback(new Error('两次输入的密码不一致')), trigger: 'blur' }] }
const oauthBusy = ref(''), unbindVisible = ref(false), unbindProvider = ref<'qq' | 'wx'>('qq'), unbindPassword = ref('')
const providers = computed(() => [{ key: 'qq' as const, label: 'QQ', enabled: !!site.value?.auth.enabled && !!site.value?.auth.qqEnabled && site.value.auth.mode !== 'email_only' }, { key: 'wx' as const, label: '微信', enabled: !!site.value?.auth.enabled && !!site.value?.auth.wxEnabled && site.value.auth.mode !== 'email_only' }])
const isLinked = (provider: string) => !!profile.value?.oauthProviders.some(item => item.provider === provider)
const errorMessage = (error: unknown) => error instanceof Error ? error.message : '操作失败，请稍后重试'
async function load() {
  loading.value = true; loadError.value = ''
  try { profile.value = await getAccountProfile(); Object.assign(editProfile, { nickName: profile.value.nickName, avatar: profile.value.avatar || '', locale: profile.value.locale || 'zh-CN' }); user.emailBindingRequired = profile.value.emailBindingRequired; if (user.emailBindingRequired) activeTab.value = 'email' }
  catch (error) { loadError.value = errorMessage(error) }
  finally { loading.value = false }
}
async function saveProfile() {
  if (!editProfile.nickName.trim()) { ElMessage.warning('请输入昵称'); return }
  profileBusy.value = true
  try { await saveAccountProfile(editProfile); await user.getInfo(); await load(); ElMessage.success('个人资料已保存') } catch (error) { ElMessage.error(errorMessage(error)) } finally { profileBusy.value = false }
}
async function uploadAvatar(event: Event) {
  const input = event.target as HTMLInputElement, file = input.files?.[0]; input.value = ''; if (!file) return
  if (!['image/jpeg', 'image/png', 'image/webp', 'image/gif'].includes(file.type) || file.size > 2 * 1024 * 1024) { ElMessage.warning('请选择 2 MB 以内的 JPG、PNG、WebP 或 GIF 图片'); return }
  avatarBusy.value = true
  try { const url = await uploadAccountAvatar(file); if (!url) throw new Error('头像上传失败'); editProfile.avatar = url; await saveAccountProfile(editProfile); await user.getInfo(); ElMessage.success('头像已更新') } catch (error) { ElMessage.error(errorMessage(error)) } finally { avatarBusy.value = false }
}
async function sendCode(purpose: 'change_old' | 'change_new') {
  const old = purpose === 'change_old'; if (!old && !(await emailFormRef.value?.validateField('email').catch(() => false))) return
  const busy = old ? oldSending : newSending; busy.value = true
  try { await sendAccountEmailCode({ purpose, ...(!old ? { email: emailForm.email.trim() } : {}) }); (old ? oldSeconds : newSeconds).value = 60; ElMessage.success('验证码已发送，请检查邮箱') } catch (error) { ElMessage.error(errorMessage(error)) } finally { busy.value = false }
}
async function saveEmail() {
  if (!(await emailFormRef.value?.validate().catch(() => false))) return
  emailBusy.value = true
  try { await changeAccountEmail({ ...emailForm, email: emailForm.email.trim() }); Object.assign(emailForm, { email: '', oldCode: '', newCode: '' }); await user.getInfo(); await load(); ElMessage.success('邮箱已验证并更新') } catch (error) { ElMessage.error(errorMessage(error)) } finally { emailBusy.value = false }
}
async function savePassword() {
  if (!(await passwordFormRef.value?.validate().catch(() => false))) return
  passwordBusy.value = true
  try { await changeAccountPassword({ oldPassword: passwordForm.oldPassword, newPassword: passwordForm.newPassword }); Object.assign(passwordForm, { oldPassword: '', newPassword: '', confirmation: '' }); user.clearSession(); ElMessage.success('密码已更新，请重新登录'); await router.replace('/login') } catch (error) { ElMessage.error(errorMessage(error)) } finally { passwordBusy.value = false }
}
async function logout() { try { await user.logOut(); await router.replace('/login') } catch (error) { ElMessage.error(errorMessage(error)) } }
async function linkOAuth(provider: 'qq' | 'wx') { oauthBusy.value = provider; try { const { url } = await bindAccountOAuth(provider); window.location.assign(url) } catch (error) { ElMessage.error(errorMessage(error)); oauthBusy.value = '' } }
function openUnbind(provider: 'qq' | 'wx') { unbindProvider.value = provider; unbindPassword.value = ''; unbindVisible.value = true }
function closeUnbind() { unbindVisible.value = false; unbindPassword.value = '' }
async function unlinkOAuth() { oauthBusy.value = unbindProvider.value; try { await unbindAccountOAuth(unbindProvider.value, unbindPassword.value); closeUnbind(); await load(); ElMessage.success('登录渠道已解绑') } catch (error) { ElMessage.error(errorMessage(error)) } finally { oauthBusy.value = '' } }
const countdown = window.setInterval(() => { if (oldSeconds.value > 0) oldSeconds.value--; if (newSeconds.value > 0) newSeconds.value-- }, 1000)
onUnmounted(() => { window.clearInterval(countdown); unbindPassword.value = ''; Object.assign(passwordForm, { oldPassword: '', newPassword: '', confirmation: '' }) })
onMounted(async () => {
  const linked = route.query.oauthLinked
  if (linked === 'qq' || linked === 'wx') { const query = { ...route.query }; delete query.oauthLinked; await router.replace({ path: route.path, query }); activeTab.value = 'security'; ElMessage.success(`${linked === 'qq' ? 'QQ' : '微信'} 已绑定当前账号`) }
  await Promise.allSettled([load(), getPublicPanConfig().then(value => { site.value = value }).catch(error => ElMessage.error(errorMessage(error)))])
})
</script>

<style scoped lang="scss">
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.account-layout { display: grid; grid-template-columns: 280px minmax(0, 1fr); align-items: start; gap: var(--wy-gap); }
.identity-card { display: flex; flex-direction: column; align-items: center; margin-top: 54px; padding: 26px 20px 10px !important; text-align: center; }
.identity-card h3 { margin: 12px 0 0; font-size: 17px; font-weight: 600; line-height: 26px; overflow-wrap: anywhere; }
.identity-card > p { margin: 0 0 14px; color: var(--wy-muted); font-size: 13px; }
.identity-card .kv-list { width: 100%; border-top: 1px solid var(--wy-line); }
.identity-card .kv-list > div { padding: 10px 0; }
.account-form { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 28px; }
.account-form > :is(.form-note, .el-button, .span-all) { grid-column: 1 / -1; }
.account-form > .el-button { justify-self: start; }
.form-note { width: 100%; margin: 6px 0 12px; color: var(--wy-muted); font-size: 13px; line-height: 1.7; overflow-wrap: anywhere; }
.avatar-editor, .code-row { display: flex; align-items: center; gap: 12px; width: 100%; }
.avatar-editor .el-button { margin: 0; }
.code-row .el-input { flex: 1; min-width: 0; }
.oauth-card { margin-top: var(--wy-gap); }
.provider-row { display: flex; align-items: center; justify-content: space-between; padding: 14px 0; border-top: 1px solid var(--wy-line); }
.provider-row strong { font-size: 14px; font-weight: 600; }
.provider-row p { margin: 1px 0 0; color: var(--wy-muted); font-size: 13px; }
:deep(.account-dialog) { max-width: calc(100vw - 28px); }
@media (max-width: 900px) {
  .account-layout { grid-template-columns: minmax(0, 1fr); }
  .account-form { display: block; }
  .identity-card { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 0 14px; margin: 0; padding: 16px !important; text-align: left; }
  .identity-card .el-avatar { --el-avatar-size: 52px !important; grid-row: 1 / 3; width: 52px; height: 52px; }
  .identity-card h3 { margin: 0; align-self: end; }
  .identity-card > p { margin: 0; }
  .identity-card .kv-list { grid-column: 1 / -1; margin-top: 14px !important; }
  .identity-card .kv-list > div:last-child { padding-bottom: 0 !important; }
}
</style>
