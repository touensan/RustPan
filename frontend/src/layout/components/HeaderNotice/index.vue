<template>
  <div>
    <el-popover ref="noticePopover" placement="bottom-end" :width="320" trigger="manual" v-model:visible="noticeVisible" popper-class="notice-popover">
      <!-- 弹出内容 -->
      <div class="notice-header">
        <span class="notice-title">通知公告</span>
        <span class="notice-mark-all" @click="markAllRead">全部已读</span>
      </div>
      <div v-if="noticeLoading" class="notice-loading">
        <el-icon class="is-loading"><Loading /></el-icon> 加载中...
      </div>
      <div v-else-if="noticeList.length === 0" class="notice-empty">
        <el-icon style="font-size:24px;display:block;margin-bottom:6px;"><Postcard /></el-icon>
        暂无公告
      </div>
      <div v-else>
        <div v-for="item in noticeList" :key="item.noticeId" class="notice-item" :class="{ 'is-read': item.isRead }" @click="previewNotice(item)">
          <el-tag size="small" :type="item.noticeType === '1' ? 'warning' : 'success'" class="notice-tag">
            {{ item.noticeType === '1' ? '通知' : '公告' }}
          </el-tag>
          <span class="notice-item-title">{{ item.noticeTitle }}</span>
          <span class="notice-item-date">{{ item.createTime }}</span>
        </div>
      </div>

      <!-- 触发器 -->
      <template #reference>
        <button class="nav-tool notice-trigger" type="button" aria-label="消息通知" @mouseenter="onNoticeEnter" @mouseleave="onNoticeLeave">
          <WyIcon :d="navIcons.notice[0]" />
          <span v-if="unreadCount > 0" class="notice-badge">{{ unreadCount }}</span>
        </button>
      </template>
    </el-popover>

    <!-- 预览弹窗 -->
    <notice-detail-view ref="noticeViewRef" />
  </div>
</template>

<script setup lang="ts">
import NoticeDetailView from './DetailView.vue'
import WyIcon from '@/components/WyIcon.vue'
import { navIcons } from '@/icons/nav'
import { listNoticeTop, markNoticeRead, markNoticeReadAll } from '@/api/system/notice'
import type { SysNotice } from '@/types/api/system/notice'

interface PopperElement extends HTMLElement {
  _noticeBound?: boolean
}

const noticePopover = ref<InstanceType<typeof import('element-plus')['ElPopover']> | null>(null)
const noticeList = ref<SysNotice[]>([])
const unreadCount = ref<number>(0)
const noticeLoading = ref<boolean>(false)
const noticeVisible = ref<boolean>(false)
const noticeLeaveTimer = ref<ReturnType<typeof setTimeout> | null>(null)
  const { proxy } = getCurrentInstance()

// 加载顶部公告列表
function loadNoticeTop(): void {
  noticeLoading.value = true
  listNoticeTop().then(res => {
    noticeList.value = res.data || []
    unreadCount.value = res.unreadCount !== undefined ? res.unreadCount : noticeList.value.filter((n: SysNotice) => !n.isRead).length
  }).finally(() => {
    noticeLoading.value = false
  })
}

onMounted(() => loadNoticeTop())

// 鼠标移入铃铛区域
function onNoticeEnter(): void {
  clearTimeout(noticeLeaveTimer.value ?? undefined)
  noticeVisible.value = true
  nextTick(() => {
    const popper = (noticePopover.value as any)?.popperRef?.contentRef as PopperElement | undefined
    if (popper && !popper._noticeBound) {
      popper._noticeBound = true
      popper.addEventListener('mouseenter', () => clearTimeout(noticeLeaveTimer.value ?? undefined))
      popper.addEventListener('mouseleave', () => {
        noticeLeaveTimer.value = setTimeout(() => { noticeVisible.value = false }, 100)
      })
    }
  })
}

// 鼠标离开铃铛区域
function onNoticeLeave(): void {
  noticeLeaveTimer.value = setTimeout(() => { noticeVisible.value = false }, 150)
}

// 预览公告详情
function previewNotice(item: SysNotice): void {
  if (!item.isRead) {
    markNoticeRead(item.noticeId!).catch(() => {})
    const idx = noticeList.value.indexOf(item)
    if (idx !== -1) noticeList.value[idx] = { ...item, isRead: true }
    unreadCount.value = Math.max(0, unreadCount.value - 1)
  }
  proxy.$refs["noticeViewRef"].open(item.noticeId)
}

// 全部已读
function markAllRead(): void {
  const ids = noticeList.value.map((n: SysNotice) => n.noticeId).join(',')
  if (!ids) return
  markNoticeReadAll(ids).catch(() => {})
  noticeList.value = noticeList.value.map((n: SysNotice) => ({ ...n, isRead: true }))
  unreadCount.value = 0
}
</script>

<style lang="scss" scoped>
.notice-trigger {
  position: relative;

  .notice-badge {
    position: absolute;
    top: 3px;
    right: 1px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 10px;
    background: #cf362d;
    color: #fff;
    font-size: 10px;
    line-height: 16px;
    text-align: center;
    pointer-events: none;
  }
}
</style>

<style lang="scss">
/* 弹层挂在 body 上，不能用 scoped */
.notice-popover.el-popover {
  padding: 8px !important;

  .notice-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px 10px;
  }

  .notice-title {
    color: var(--wy-text);
    font-size: 15px;
    font-weight: 700;
  }

  .notice-mark-all {
    color: var(--wy-accent-ink);
    font-size: 13px;
    cursor: pointer;
  }

  .notice-loading,
  .notice-empty {
    padding: 28px;
    color: var(--wy-muted);
    font-size: 13px;
    line-height: 1.8;
    text-align: center;
  }

  .notice-item {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 10px;
    border-radius: var(--wy-r-sm);
    cursor: pointer;

    &:hover { background: var(--wy-soft); }
    &.is-read .notice-item-title { color: var(--wy-muted); font-weight: 400; }
  }

  .notice-tag { flex-shrink: 0; }

  .notice-item-title {
    flex: 1;
    overflow: hidden;
    color: var(--wy-text);
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .notice-item-date {
    flex-shrink: 0;
    color: var(--wy-muted);
    font-size: 12px;
  }
}
</style>
