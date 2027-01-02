<template>
  <div class="account-management" :class="{ 'app-container': !embedded, 'is-embedded': embedded }">
    <div v-if="!embedded" class="page-heading"><div><h1>账户与邮件配置</h1><p>设置注册登录方式、站点联络信息和验证邮件。</p></div><el-button v-if="canSystem" @click="router.push('/system/settings')">打开统一系统配置</el-button></div>
    <el-alert v-if="canView && !canEdit" title="当前为只读配置；认证与站点联络信息由根管理员保存。" type="info" :closable="false" class="notice" />
    <el-tabs v-model="activeTab">
      <el-tab-pane v-if="canView" label="注册与登录" name="auth"><el-card shadow="never" v-loading="authLoading">
        <el-alert v-if="authError" :title="authError" type="error" :closable="false"><el-button link @click="loadAuth">重新加载</el-button></el-alert>
        <el-form v-if="authLoaded" :model="authForm" label-position="top" class="settings-form" :disabled="!canEdit" @submit.prevent="saveAuth">
          <div class="switch-grid"><el-form-item label="开放用户登录"><el-switch v-model="authForm.enabled" /></el-form-item><el-form-item label="允许邮箱注册"><el-switch v-model="authForm.allowRegister" /></el-form-item></div>
          <el-form-item label="登录方式"><el-select v-model="authForm.mode"><el-option label="密码与快捷登录" value="hybrid" /><el-option label="仅账号 / 邮箱密码" value="email_only" /><el-option label="仅快捷登录" value="oauth_only" /></el-select><p class="form-note">根管理员保留用户名密码入口，便于维护登录配置。</p></el-form-item>
          <el-form-item label="保持登录天数"><el-input-number v-model="authForm.rememberLoginDays" :min="1" :max="365" controls-position="right" /></el-form-item>
          <el-divider content-position="left">QQ / 微信快捷登录</el-divider>
          <div class="switch-grid"><el-form-item label="启用 QQ"><el-switch v-model="authForm.qqEnabled" /></el-form-item><el-form-item label="启用微信"><el-switch v-model="authForm.wxEnabled" /></el-form-item><el-form-item label="快捷登录后要求验证邮箱"><el-switch v-model="authForm.forceBindEmail" /></el-form-item></div>
          <el-form-item label="聚合登录接口地址"><el-input v-model="authForm.apiUrl" placeholder="https://…" autocomplete="off" /></el-form-item><el-form-item label="应用 ID"><el-input v-model="authForm.appId" autocomplete="off" /></el-form-item><el-form-item label="应用密钥"><el-input v-model="authForm.appKey" type="password" show-password autocomplete="new-password" /><p class="form-note">星号表示已保存的密钥，保持原值即可保留。</p></el-form-item>
          <el-button v-if="canEdit" type="primary" native-type="submit" :loading="authSaving">保存登录配置</el-button>
        </el-form>
      </el-card></el-tab-pane>
      <el-tab-pane v-if="canView" label="站点联络与条款" name="contact"><el-card shadow="never" v-loading="contactLoading">
        <el-alert v-if="contactError" :title="contactError" type="error" :closable="false"><el-button link @click="loadContact">重新加载</el-button></el-alert>
        <el-form v-if="contactLoaded" :model="contactForm" label-position="top" class="settings-form" :disabled="!canEdit" @submit.prevent="saveContact">
          <el-form-item label="公开站长联络信息"><el-switch v-model="contactForm.contactEnabled" /></el-form-item><el-form-item label="联络入口标题"><el-input v-model="contactForm.contactTitle" maxlength="100" /></el-form-item><el-form-item label="联络说明"><el-input v-model="contactForm.contactText" type="textarea" :rows="3" maxlength="4000" show-word-limit /></el-form-item><el-form-item label="联络邮箱"><el-input v-model="contactForm.contactEmail" type="email" /></el-form-item><el-form-item label="联络网址"><el-input v-model="contactForm.contactUrl" placeholder="https://…" /></el-form-item><el-form-item label="联络二维码图片地址"><el-input v-model="contactForm.contactQrUrl" placeholder="https://…" /></el-form-item><el-form-item label="服务条款"><el-input v-model="contactForm.termsText" type="textarea" :rows="5" maxlength="12000" show-word-limit /></el-form-item><el-form-item label="隐私说明"><el-input v-model="contactForm.privacyText" type="textarea" :rows="5" maxlength="12000" show-word-limit /></el-form-item><el-button v-if="canEdit" type="primary" native-type="submit" :loading="contactSaving">保存联络与条款</el-button>
        </el-form>
      </el-card></el-tab-pane>
      <el-tab-pane v-if="canMail" label="邮件模板" name="templates"><el-card shadow="never" v-loading="templatesLoading">
        <div class="panel-tools"><p>验证码模板用于注册、找回密码和更换邮箱。</p><div><el-button @click="loadTemplates">刷新</el-button><el-button v-if="canMailEdit" type="primary" @click="editTemplate()">新增模板</el-button></div></div>
        <el-alert v-if="templatesError" :title="templatesError" type="error" :closable="false" />
        <div v-if="templates.length" class="template-list"><article v-for="item in templates" :key="item.code" class="template-item"><div><strong>{{ item.subject }}</strong><p>{{ item.code }} · {{ item.updatedAt || '尚无更新时间' }}</p></div><div><el-tag :type="item.enabled ? 'success' : 'info'">{{ item.enabled ? '启用' : '停用' }}</el-tag><el-button link type="primary" @click="editTemplate(item)">{{ canMailEdit ? '编辑与预览' : '查看模板' }}</el-button></div></article></div><el-empty v-else-if="!templatesLoading && !templatesError" description="暂无邮件模板" />
      </el-card></el-tab-pane>
      <el-tab-pane v-if="canMail" label="邮件发送记录" name="logs"><el-card shadow="never" v-loading="logsLoading">
        <div class="panel-tools"><p>查看发送队列、尝试次数和投递结果。</p><el-button @click="loadLogs">刷新记录</el-button></div><el-alert v-if="logsError" :title="logsError" type="error" :closable="false" />
        <el-table class="desktop-logs" :data="logs"><el-table-column prop="mailId" label="编号" width="85" /><el-table-column prop="userId" label="用户 ID" width="100" /><el-table-column label="用途" min-width="105"><template #default="{ row }">{{ purposeLabel(row.purpose) }}</template></el-table-column><el-table-column label="状态" width="95"><template #default="{ row }"><el-tag :type="statusType(row.status)">{{ statusLabel(row.status) }}</el-tag></template></el-table-column><el-table-column prop="attempts" label="次数" width="70" /><el-table-column prop="lastError" label="结果说明" min-width="180" show-overflow-tooltip /><el-table-column prop="createdAt" label="创建时间" min-width="165" /><el-table-column prop="sentAt" label="发送时间" min-width="165" /></el-table>
        <div class="mobile-logs"><article v-for="row in logs" :key="row.mailId" class="log-item"><div><strong>#{{ row.mailId }} · {{ purposeLabel(row.purpose) }}</strong><el-tag :type="statusType(row.status)">{{ statusLabel(row.status) }}</el-tag></div><p>用户 {{ row.userId || '—' }} · 已尝试 {{ row.attempts }} 次</p><p>{{ row.createdAt }}</p><p v-if="row.lastError" class="error-text">{{ row.lastError }}</p></article><el-empty v-if="!logs.length && !logsLoading && !logsError" description="暂无发送记录" /></div>
        <div class="pagination"><el-pagination v-model:current-page="pageNum" v-model:page-size="pageSize" :total="total" :page-sizes="[5, 10, 20, 50, 100]" layout="total, sizes, prev, pager, next" :pager-count="5" @current-change="loadLogs" @size-change="sizeChanged" /></div>
      </el-card></el-tab-pane>
    </el-tabs>
    <el-empty v-if="!canView && !canMail" description="当前账号没有配置查看权限" />
    <el-dialog v-model="templateVisible" :title="canMailEdit ? '编辑邮件模板' : '查看邮件模板'" width="780px" class="template-dialog" :close-on-click-modal="false">
      <el-form label-position="top" :disabled="!canMailEdit"><el-form-item label="模板标识"><el-input v-model="templateForm.code" :disabled="templateExisting" maxlength="40" placeholder="小写字母、数字、下划线" /></el-form-item><el-form-item label="主题"><el-input v-model="templateForm.subject" maxlength="160" /></el-form-item><el-form-item label="正文"><el-input v-model="templateForm.body" type="textarea" :rows="7" maxlength="16000" show-word-limit /></el-form-item><p class="form-note" v-text="'支持 {{site}}、{{action}}、{{code}}；验证码模板必须保留 {{code}}。'" /><el-form-item label="启用模板"><el-switch v-model="templateForm.enabled" /></el-form-item></el-form>
      <el-divider content-position="left">文字预览</el-divider><div class="mail-preview"><strong>{{ preview(templateForm.subject) }}</strong><pre>{{ preview(templateForm.body) }}</pre></div>
      <template #footer><el-button @click="templateVisible = false">关闭</el-button><el-button v-if="canMailEdit" type="primary" :loading="templateSaving" @click="saveTemplate">保存模板</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import auth from '@/plugins/auth'
import useUserStore from '@/store/modules/user'
import { getAuthSettings, getContactSettings, getMailLogs, getMailTemplates, saveAuthSettings, saveContactSettings, saveMailTemplate, type AuthSettings, type ContactSettings, type MailLog, type MailTemplate } from '@/api/pan-account'
defineProps<{ embedded?: boolean }>()
const router = useRouter(), user = useUserStore()
const canView = computed(() => auth.hasPermi('pan:account:config:view')), canEdit = computed(() => Number(user.id) === 1 && auth.hasPermi('pan:account:config:edit'))
const canMail = computed(() => auth.hasPermi('pan:mail:list')), canMailEdit = computed(() => auth.hasPermi('pan:mail:edit')), canSystem = computed(() => auth.hasPermi('system:setting:list'))
const activeTab = ref(canView.value ? 'auth' : 'templates')
const authForm = reactive<AuthSettings>({ enabled: true, allowRegister: true, mode: 'hybrid', apiUrl: '', appId: '', appKey: '', qqEnabled: false, wxEnabled: false, forceBindEmail: false, rememberLoginDays: 30 })
const contactForm = reactive<ContactSettings>({ contactEnabled: false, contactTitle: '联系站长', contactText: '', contactEmail: '', contactUrl: '', contactQrUrl: '', termsText: '', privacyText: '' })
const authLoading = ref(false), authSaving = ref(false), authLoaded = ref(false), authError = ref(''), contactLoading = ref(false), contactSaving = ref(false), contactLoaded = ref(false), contactError = ref('')
const templates = ref<MailTemplate[]>([]), templatesLoading = ref(false), templatesError = ref(''), templateVisible = ref(false), templateExisting = ref(false), templateSaving = ref(false)
const templateForm = reactive({ code: '', subject: '', body: '', enabled: true })
const logs = ref<MailLog[]>([]), logsLoading = ref(false), logsError = ref(''), pageNum = ref(1), pageSize = ref(10), total = ref(0)
const message = (error: unknown) => error instanceof Error ? error.message : '操作失败，请稍后重试'
async function loadAuth() { authLoaded.value = false; authLoading.value = true; authError.value = ''; try { const config = await getAuthSettings(); if (typeof config?.appKey !== 'string') throw new Error('登录配置未完整加载，请重试'); Object.assign(authForm, config); authLoaded.value = true } catch (error) { authError.value = message(error) } finally { authLoading.value = false } }
async function loadContact() { contactLoading.value = true; contactError.value = ''; try { Object.assign(contactForm, await getContactSettings()); contactLoaded.value = true } catch (error) { contactError.value = message(error) } finally { contactLoading.value = false } }
async function saveAuth() { if (!canEdit.value || authSaving.value || !authLoaded.value || authLoading.value) return; authSaving.value = true; try { await saveAuthSettings(authForm); await loadAuth(); ElMessage.success('登录配置已保存') } catch (error) { ElMessage.error(message(error)) } finally { authSaving.value = false } }
async function saveContact() { if (!canEdit.value || contactSaving.value) return; contactSaving.value = true; try { await saveContactSettings(contactForm); await loadContact(); ElMessage.success('站点联络与条款已保存') } catch (error) { ElMessage.error(message(error)) } finally { contactSaving.value = false } }
async function loadTemplates() { templatesLoading.value = true; templatesError.value = ''; try { templates.value = await getMailTemplates() } catch (error) { templatesError.value = message(error) } finally { templatesLoading.value = false } }
function editTemplate(item?: MailTemplate) { templateExisting.value = !!item; Object.assign(templateForm, item ? { code: item.code, subject: item.subject, body: item.body, enabled: !!item.enabled } : { code: '', subject: '', body: '', enabled: true }); templateVisible.value = true }
function preview(value: string) { return value.replaceAll('{{site}}', 'RustPan').replaceAll('{{action}}', '注册账号').replaceAll('{{code}}', '123456') }
async function saveTemplate() {
  if (!canMailEdit.value) return
  if (!/^[a-z0-9_]{1,40}$/.test(templateForm.code) || !templateForm.subject.trim() || !templateForm.body.trim() || /[\r\n]/.test(templateForm.subject)) { ElMessage.warning('请填写有效标识、单行主题和正文'); return }
  if (templateForm.code === 'verify_code' && !templateForm.body.includes('{{code}}')) { ElMessage.warning('验证码模板必须保留 {{code}}'); return }
  templateSaving.value = true
  try { await saveMailTemplate(templateForm); templateVisible.value = false; await loadTemplates(); ElMessage.success('邮件模板已保存') } catch (error) { ElMessage.error(message(error)) } finally { templateSaving.value = false }
}
async function loadLogs() { logsLoading.value = true; logsError.value = ''; try { const result = await getMailLogs(pageNum.value, pageSize.value); logs.value = result.rows || []; total.value = result.total || 0 } catch (error) { logsError.value = message(error) } finally { logsLoading.value = false } }
function sizeChanged() { pageNum.value = 1; void loadLogs() }
const purposes: Record<string, string> = { register: '注册验证', reset: '找回密码', change_old: '验证旧邮箱', change_new: '验证新邮箱' }
const purposeLabel = (purpose: string) => purposes[purpose] || purpose
const statuses: Record<string, string> = { pending: '待发送', processing: '发送中', sent: '已发送', failed: '失败' }
const statusLabel = (status: string) => statuses[status] || status
const statusType = (status: string): 'success' | 'danger' | 'warning' | 'info' => status === 'sent' ? 'success' : status === 'failed' ? 'danger' : status === 'processing' ? 'warning' : 'info'
onMounted(async () => { await Promise.allSettled([...(canView.value ? [loadAuth(), loadContact()] : []), ...(canMail.value ? [loadTemplates(), loadLogs()] : [])]) })
</script>

<style scoped lang="scss">
.account-management.is-embedded { max-width: none; }
.page-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.notice { margin-bottom: 14px; }
.settings-form { max-width: 720px; }
.settings-form .el-alert { margin-bottom: 16px; }
.switch-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px 14px; margin-bottom: 18px; }
/* 开关单独成行：左边名称，右边开关 */
.switch-grid > .el-form-item { display: flex; align-items: center; justify-content: space-between; margin: 0; padding: 8px 14px; border-radius: 12px; background: var(--wy-soft); }
.switch-grid > .el-form-item :deep(.el-form-item__label) { margin: 0; padding: 0; line-height: 24px; }
.switch-grid > .el-form-item :deep(.el-form-item__content) { flex: 0 0 auto; }
.form-note, .panel-tools p { width: 100%; margin: 6px 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.panel-tools { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 12px; }
.panel-tools p { width: auto; margin: 0; }
.panel-tools > div { white-space: nowrap; }
.template-item { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 14px 0; border-top: 1px solid var(--wy-line); }
.template-item strong { font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
.template-item p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13px; }
.template-item > div:last-child { display: flex; flex: 0 0 auto; align-items: center; gap: 14px; }
.mail-preview { padding: 16px 18px; border-radius: 12px; background: var(--wy-soft); }
.mail-preview pre { font-family: inherit; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; }
.mobile-logs { display: none; }
:deep(.template-dialog) { max-width: calc(100vw - 28px); }
@media (max-width: 680px) {
  .page-heading, .panel-tools, .template-item { align-items: flex-start; flex-direction: column; }
  .template-item { gap: 6px; }
  .desktop-logs { display: none; }
  .mobile-logs { display: block; }
  .log-item { padding: 13px 0; border-top: 1px solid var(--wy-line); }
  .log-item > div { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .log-item strong { font-size: 14px; font-weight: 600; }
  .log-item p { margin: 2px 0 0; color: var(--wy-muted); font-size: 13px; overflow-wrap: anywhere; }
  .log-item .error-text { color: var(--wy-danger-ink); }
  :deep(.el-pagination__sizes) { display: none; }
}
</style>
