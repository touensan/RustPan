import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import ElementPlus from 'element-plus'
import locale from 'element-plus/es/locale/lang/zh-cn'
import enLocale from 'element-plus/es/locale/lang/en'
import jaLocale from 'element-plus/es/locale/lang/ja'
import 'element-plus/dist/index.css'
import 'element-plus/theme-chalk/dark/css-vars.css'
import './style.scss'
import '@/assets/styles/whiteyun-native.scss'
import App from './App.vue'
import Home from './Home.vue'
import Upload from './Upload.vue'
import FileDetail from './FileDetail.vue'
import Share from './Share.vue'
import PaymentReturn from './PaymentReturn.vue'
import ApiDocs from './ApiDocs.vue'
import About from './About.vue'
import { captureReferral } from '@/api/pan-paid'
import { installDocumentTranslations, localePrefix, portalLocale } from './i18n'
captureReferral()

const router = createRouter({
  history: createWebHistory(localePrefix ? `${localePrefix}/` : '/'),
  routes: [{ path: '/', component: Home }, { path: '/upload', component: Upload }, { path: '/api-docs', component: ApiDocs }, { path: '/about', component: About }, { path: '/f/:id', alias: ['/player/:id', '/pan/f/:id', '/pan/player/:id'], component: FileDetail }, { path: '/s/:code', alias: ['/pan/s/:code'], component: Share }, { path: '/pay/return', alias: ['/pan/pay/return'], component: PaymentReturn }, { path: '/:pathMatch(.*)*', component: FileDetail }],
  scrollBehavior(to, from, savedPosition) {
    if (savedPosition) return savedPosition
    if (to.path === from.path) return false
    return { top: 0 }
  }
})
router.beforeEach(to => {
  captureReferral()
  if (document.documentElement.dataset.uploadHost === location.hostname && to.path !== '/upload') return { path: '/upload', replace: true }
})
createApp(App).use(router).use(ElementPlus, { locale: portalLocale === 'en' ? enLocale : portalLocale === 'jp' ? jaLocale : locale }).mount('#app')
installDocumentTranslations()
