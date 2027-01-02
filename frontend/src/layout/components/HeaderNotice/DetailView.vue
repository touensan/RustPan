<template>
  <el-drawer v-model="visible" title="公告详情" direction="rtl" size="50%" append-to-body :before-close="handleClose" class="notice-detail-drawer">
    <div v-loading="loading" class="notice-detail-drawer__body">
      <div v-if="!detail" class="notice-empty">
        <el-icon><Document /></el-icon>
        <span>暂无数据</span>
      </div>
      <div v-else class="notice-page">
        <div class="notice-type-wrap">
          <span v-if="detail.noticeType === '1'" class="notice-type-tag type-notify">
            <el-icon><Bell /></el-icon> 通知
          </span>
          <span v-else-if="detail.noticeType === '2'" class="notice-type-tag type-announce">
            <el-icon><Message /></el-icon> 公告
          </span>
          <span v-else class="notice-type-tag type-notify">
            <el-icon><Document /></el-icon> 消息
          </span>
        </div>

        <h1 class="notice-title">{{ detail.noticeTitle }}</h1>

        <div class="notice-meta">
          <span class="meta-item">
            <el-icon><User /></el-icon>
            <span>{{ detail.createBy || '—' }}</span>
          </span>
          <span class="meta-item">
            <el-icon><Clock /></el-icon>
            <span>{{ detail.createTime || '—' }}</span>
          </span>
          <span class="meta-item">
            <span :class="['status-dot', isStatusNormal ? 'status-ok' : 'status-off']"></span>
            <span>{{ isStatusNormal ? '正常' : '已关闭' }}</span>
          </span>
        </div>

        <div class="notice-body">
          <div v-if="hasContent" class="notice-content" v-html="detail.noticeContent" />
          <div v-else class="notice-empty notice-empty--inner">
            <el-icon><Document /></el-icon> 暂无内容
          </div>
        </div>
      </div>
    </div>
  </el-drawer>
</template>

<script setup lang="ts">
import { getNotice } from '@/api/system/notice'
import type { SysNotice } from '@/types/api/system/notice'

const visible = ref<boolean>(false)
const loading = ref<boolean>(false)
const detail: Ref<SysNotice | null> = ref<SysNotice | null>(null)

const isStatusNormal = computed<boolean>(() => {
  const status = detail.value && detail.value.status
  return status === '0' || status === 0
})

const hasContent = computed<boolean>(() => {
  const content = detail.value && detail.value.noticeContent
  return content != null && String(content).trim() !== ''
})

function open(payload: any) {
  let id = null
  let preset = null
  if (payload != null && typeof payload === 'object') {
    id = payload.noticeId
    if (payload.noticeContent != null) {
      preset = payload
    }
  } else {
    id = payload
  }
  visible.value = true
  if (preset) {
    detail.value = preset
    return
  }
  if (id == null || id === '') {
    detail.value = null
    return
  }
  loading.value = true
  detail.value = null
  getNotice(id).then(res => {
    detail.value = res.data
  }).catch(() => {
    detail.value = null
  }).finally(() => {
    loading.value = false
  })
}

function handleClose() {
  visible.value = false
  detail.value = null
  loading.value = false
}

defineExpose({
  open
})
</script>

<style lang="scss" scoped>
.notice-detail-drawer__body { height: 100%; padding: 18px 20px 24px; overflow: auto; box-sizing: border-box; }
.notice-page { max-width: 760px; margin: 0 auto; }
.notice-type-tag { display: inline-flex; align-items: center; gap: 5px; margin-bottom: 10px; padding: 3px 12px; border-radius: 8px; font-size: 13px; font-weight: 600; }
.type-notify { background: var(--el-color-warning-light-9); color: var(--wy-warning-ink); }
.type-announce { background: var(--el-color-success-light-9); color: var(--wy-success-ink); }
.notice-title { margin: 0; font-size: 22px; font-weight: 700; line-height: 1.45; }
.notice-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 16px; margin: 8px 0 18px; color: var(--wy-muted); font-size: 13px; }
.meta-item { display: flex; align-items: center; gap: 5px; }
.status-dot { display: inline-block; width: 7px; height: 7px; border-radius: 50%; }
.status-ok { background: var(--el-color-success); }
.status-off { background: var(--el-color-danger); }
.notice-body { min-height: 120px; padding: 22px 24px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.notice-content { font-size: 15px; line-height: 1.85; word-break: break-word; }
.notice-content :deep(p) { margin: 0 0 1em; }
.notice-content :deep(h1), .notice-content :deep(h2), .notice-content :deep(h3) { margin: 1.4em 0 .6em; font-weight: 700; }
.notice-content :deep(h1) { font-size: 19px; }
.notice-content :deep(h2) { font-size: 17px; }
.notice-content :deep(h3) { font-size: 15px; }
.notice-content :deep(a) { color: var(--wy-accent-ink); text-decoration: underline; }
.notice-content :deep(img) { max-width: 100%; margin: 8px 0; border-radius: 10px; }
.notice-content :deep(ul), .notice-content :deep(ol) { margin: 0 0 1em; padding-left: 20px; }
.notice-content :deep(li) { margin-bottom: 4px; }
.notice-content :deep(blockquote) { margin: 1em 0; padding: 12px 16px; border-radius: 12px; background: var(--wy-soft); color: var(--wy-regular); }
.notice-content :deep(table) { width: 100%; margin: 1em 0; border-collapse: collapse; font-size: 14px; }
.notice-content :deep(table th), .notice-content :deep(table td) { padding: 8px 12px; border: 1px solid var(--wy-border); }
.notice-content :deep(table th) { background: var(--wy-soft); font-weight: 600; }
.notice-empty { padding: 40px 0; color: var(--wy-muted); font-size: 14px; text-align: center; }
.notice-empty .el-icon { display: inline-flex; margin-bottom: 10px; font-size: 28px; }
.notice-empty--inner { padding: 32px 0; }
@media (max-width: 680px) { .notice-detail-drawer__body { padding: 14px 12px 20px; } .notice-body { padding: 18px 16px; } }
</style>

<style lang="scss">
.notice-detail-drawer .el-drawer__header { margin-bottom: 0; padding: 18px 20px; }
.notice-detail-drawer .el-drawer__body { padding: 0; background: var(--wy-bg); }
@media (max-width: 680px) { .notice-detail-drawer.el-drawer { width: 100% !important; } }
</style>
