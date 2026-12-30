<template><section class="payment-return"><router-link class="back-link" to="/">返回首页</router-link><el-card shadow="never"><template #header><h1>核对购买结果</h1></template><OrderPanel v-if="validId" :order-id="orderId" query-on-open /><el-result v-else icon="warning" title="订单链接无效" sub-title="请返回原购买页面查看订单。" /></el-card></section></template>
<script setup lang="ts">
import { computed, watch } from 'vue'
import { useRoute } from 'vue-router'
import OrderPanel from '@/components/PanPurchase/OrderPanel.vue'
import type { PortalSite } from './api'
defineProps<{ site?: PortalSite }>()
const route = useRoute(), orderId = computed(() => typeof route.query.orderId === 'string' ? route.query.orderId : ''), validId = computed(() => /^[a-zA-Z0-9_-]{1,80}$/.test(orderId.value))
watch(orderId, () => { document.title = '核对购买结果'; document.querySelector('meta[name="robots"]')?.setAttribute('content', 'noindex, nofollow') }, { immediate: true })
</script>
<style scoped>.payment-return{max-width:760px;margin:0 auto}.payment-return h1{font-size:22px;margin:0}@media(max-width:600px){.payment-return :deep(.el-card__body){padding:16px}}</style>
