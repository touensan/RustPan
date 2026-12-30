import router from '@/router'
import cache from '@/plugins/cache'
import { ElMessageBox } from 'element-plus'
import { login, logout, getInfo } from '@/api/login'
import { getToken, setToken, removeToken } from '@/utils/auth'
import { isHttp, isEmpty } from "@/utils/validate"
import useLockStore from '@/store/modules/lock'
import { generatedAvatar } from '@/utils/avatar'
import { getAccountProfile } from '@/api/pan-account'

interface UserState {
  token: string | undefined
  id: string | number
  name: string
  nickName: string
  avatar: string
  roles: string[]
  permissions: string[]
  emailBindingRequired: boolean
}

const useUserStore = defineStore(
  'user',
  {
    state: (): UserState => ({
      token: getToken(),
      id: '',
      name: '',
      nickName: '',
      avatar: '',
      roles: [],
      permissions: [],
      emailBindingRequired: false
    }),
    actions: {
      clearSession() {
        this.token = ''
        this.roles = []
        this.permissions = []
        this.emailBindingRequired = false
        removeToken()
      },
      // 登录
      acceptToken(token: string, expiresInSeconds?: number) {
        if (!/^[a-f0-9]{64}$/i.test(token)) throw new Error('登录令牌无效，请重试')
        setToken(token, expiresInSeconds)
        this.token = token
        this.roles = []
        this.permissions = []
        this.emailBindingRequired = false
        useLockStore().unlockScreen()
      },
      login(userInfo: { username: string; password: string; code: string; uuid: string; rememberMe?: boolean | string }) {
        const username = userInfo.username.trim()
        const password = userInfo.password
        const code = userInfo.code
        const uuid = userInfo.uuid
        return new Promise<void>((resolve, reject) => {
          const remember = userInfo.rememberMe === true
          login(username, password, code, uuid, remember).then(res => {
            this.acceptToken(res.token, remember ? res.expiresInSeconds || 30 * 86400 : undefined)
            resolve()
          }).catch(error => {
            reject(error)
          })
        })
      },
      // 获取用户信息
      getInfo() {
        return new Promise((resolve, reject) => {
          getInfo().then(async res => {
            const user = res.user
            let avatar = user.avatar || ''
            if (!isHttp(avatar)) {
              avatar = (isEmpty(avatar)) ? generatedAvatar(user.nickName || user.userName, user.userId) : avatar.startsWith('/uploads/') ? avatar : import.meta.env.VITE_APP_BASE_API + avatar
            }
            if (res.roles && res.roles.length > 0) { // 验证返回的roles是否是一个非空数组
              this.roles = res.roles
            } else {
              this.roles = ['ROLE_DEFAULT']
            }
            // Always replace permissions, including after all roles are revoked.
            this.permissions = Array.isArray(res.permissions) ? res.permissions : []
            this.id = user.userId || ''
            this.name = user.userName || ''
            this.nickName = user.nickName || ''
            this.avatar = avatar
            const account = await getAccountProfile()
            this.emailBindingRequired = account.emailBindingRequired && Number(user.userId) !== 1
            cache.session.set('pwrChrtype', res.pwdChrtype)
            /* 初始密码提示 */
            if(res.isDefaultModifyPwd) {
              ElMessageBox.confirm('您的密码还是初始密码，请修改密码！',  '安全提示', {  confirmButtonText: '确定',  cancelButtonText: '取消',  type: 'warning' }).then(() => {
                router.push({ name: 'Profile', params: { activeTab: 'resetPwd' } })
              }).catch(() => {})
            }
            /* 过期密码提示 */
            if(!res.isDefaultModifyPwd && res.isPasswordExpired) {
              ElMessageBox.confirm('您的密码已过期，请尽快修改密码！',  '安全提示', {  confirmButtonText: '确定',  cancelButtonText: '取消',  type: 'warning' }).then(() => {
                router.push({ name: 'Profile', params: { activeTab: 'resetPwd' } })
              }).catch(() => {})
            }
            resolve(res)
          }).catch(error => {
            reject(error)
          })
        })
      },
      // 退出系统
      logOut() {
        return new Promise<void>((resolve, reject) => {
          logout().then(() => {
            this.token = ''
            this.roles = []
            this.permissions = []
            this.emailBindingRequired = false
            removeToken()
            resolve()
          }).catch((error: any) => {
            reject(error)
          })
        })
      }
    }
  })

export default useUserStore
