<template>
  <AuthShell class="lock-page" :width="380">
    <template #before>
      <div class="lock-time">{{ currentTime }}</div>
      <div class="lock-date">{{ currentDate }}</div>
    </template>
    <div class="lock-card">
      <div class="avatar-wrap">
        <img :src="userStore.avatar" class="lock-avatar" alt="" @error="onAvatarError" />
        <span class="lock-icon"><el-icon><Lock /></el-icon></span>
      </div>
      <div class="lock-username">{{ userStore.nickName }}</div>
      <div class="lock-hint">系统已锁定，请输入密码解锁</div>
      <div class="input-wrap" :class="{ shake: isShaking }">
        <input ref="passwordInput" v-model="password" type="password" placeholder="请输入登录密码" aria-label="登录密码" class="lock-input" @keydown.enter="handleUnlock" autocomplete="off" />
        <button class="unlock-btn" type="button" aria-label="解锁" @click="handleUnlock" :disabled="loading"><el-icon><Right v-if="!loading" /><Lock v-else /></el-icon></button>
      </div>
      <div v-if="errorMsg" class="lock-error" role="alert">{{ errorMsg }}</div>
      <el-button class="lock-logout" link @click="goLogin">退出重新登录</el-button>
    </div>
  </AuthShell>
</template>

<script setup lang="ts">
import { useRouter } from 'vue-router'
import { Lock, Right } from '@element-plus/icons-vue'
import AuthShell from '@/components/AuthShell.vue'
import useUserStore from '@/store/modules/user'
import useLockStore from '@/store/modules/lock'
import { unlockScreen } from '@/api/login'
import { generatedAvatar } from '@/utils/avatar'

const router = useRouter()
const userStore = useUserStore()
const lockStore = useLockStore()

const password = ref<string>('')
const loading = ref<boolean>(false)
const errorMsg = ref<string>('')
const isShaking = ref<boolean>(false)
const currentTime = ref<string>('')
const currentDate = ref<string>('')
const passwordInput = ref<HTMLInputElement | null>(null)

let timer: any = null

const onAvatarError = (e: Event) => {
  (e.target as HTMLImageElement).src = generatedAvatar(userStore.nickName || userStore.name, userStore.id)
}

const startClock = () => {
  const update = () => {
    const now = new Date()
    const pad = (n: number) => String(n).padStart(2, '0')
    currentTime.value = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`
    const days = ['星期日', '星期一', '星期二', '星期三', '星期四', '星期五', '星期六']
    currentDate.value = `${now.getFullYear()}年${now.getMonth() + 1}月${now.getDate()}日 ${days[now.getDay()]}`
  }
  update()
  timer = setInterval(update, 1000)
}

const handleUnlock = async () => {
  if (!password.value) {
    showError('请输入密码')
    return
  }
  loading.value = true
  errorMsg.value = ''
  try {
    await unlockScreen(password.value)
    const lockPath = lockStore.lockPath
    lockStore.unlockScreen()
    router.replace(lockPath)
  } catch (err: any) {
    const msg = typeof err === 'string' ? err : err?.message
    showError(!msg || msg === 'error' ? '解锁失败，请检查密码后重试' : msg)
    password.value = ''
    nextTick(() => passwordInput.value?.focus())
  } finally {
    loading.value = false
  }
}

const showError = (msg: string) => {
  errorMsg.value = msg
  isShaking.value = true
  setTimeout(() => { isShaking.value = false }, 600)
}

const goLogin = () => {
  lockStore.unlockScreen()
  userStore.logOut().then(() => {
    router.push('/login')
  })
}

onMounted(() => {
  startClock()
  nextTick(() => passwordInput.value?.focus())
})

onBeforeUnmount(() => {
  clearInterval(timer)
})
</script>

<style scoped>
.lock-page { position: fixed; inset: 0; z-index: 9999; }
.lock-time { position: relative; margin-top: auto; font-size: 60px; font-weight: 650; letter-spacing: -.02em; line-height: 1.2; font-variant-numeric: tabular-nums; }
.lock-date { position: relative; margin: 4px 0 28px; color: var(--wy-regular); font-size: 16px; }
.lock-card { display: flex; flex-direction: column; align-items: center; }
.avatar-wrap { position: relative; margin-bottom: 14px; }
.lock-avatar { display: block; width: 72px; height: 72px; border-radius: 20px; object-fit: cover; }
.lock-icon { position: absolute; right: -6px; bottom: -6px; display: grid; place-items: center; width: 30px; height: 30px; border: 3px solid var(--wy-surface); border-radius: 50%; background: var(--wy-soft-strong); color: var(--wy-text); font-size: 14px; box-sizing: content-box; }
.lock-username { font-size: 19px; font-weight: 700; }
.lock-hint { margin: 4px 0 22px; color: var(--wy-muted); font-size: 14px; }
.input-wrap { display: flex; align-items: center; width: 100%; padding: 4px 4px 4px 14px; border: 1px solid var(--wy-border); border-radius: 12px; box-sizing: border-box; }
.input-wrap:focus-within { border-color: var(--el-color-primary); }
.input-wrap.shake { animation: shake .5s ease; }
@keyframes shake { 0%, 100% { transform: translateX(0); } 20%, 60% { transform: translateX(-7px); } 40%, 80% { transform: translateX(7px); } }
.lock-input { flex: 1; min-width: 0; padding: 8px 0; border: 0; outline: none; background: transparent; color: var(--wy-text); font-size: 16px; }
.lock-input::placeholder { color: var(--el-text-color-placeholder); }
.unlock-btn { display: grid; place-items: center; flex-shrink: 0; width: 38px; height: 38px; border: 0; border-radius: 9px; background: var(--wy-ink); color: var(--wy-on-ink); font-size: 18px; cursor: pointer; }
.unlock-btn:hover:not(:disabled) { background: var(--wy-ink-hover); }
.unlock-btn:disabled { opacity: .6; cursor: not-allowed; }
.lock-error { margin-top: 12px; color: var(--wy-danger-ink); font-size: 14px; text-align: center; }
.lock-logout { margin-top: 20px; }
@media (max-width: 520px) { .lock-time { font-size: 52px; } }
@media (prefers-reduced-motion: reduce) { .input-wrap.shake { animation: none; } }
</style>
