<template>
  <div class="app-container files-page" :class="{ 'is-management': management }" @dragover.prevent @drop.prevent="dropFiles">
    <header class="page-heading">
      <div><h1>{{ fastUpload ? '高速上传' : uploadOnly ? '文件上传' : management ? '文件管理' : trash ? '回收站' : '我的文件' }}</h1><p>{{ fastUpload ? '当前通过亚太上传域名传输；上传完成后可前往主站查看文件。' : uploadOnly ? '选择文件并设置交付方式，上传进度和检测结果会集中显示在这里。' : management ? '查看并维护全站权限范围内的文件。' : trash ? '误删的文件可以恢复，彻底删除后无法找回。' : '查看、搜索和整理自己上传的文件。' }}</p></div>
      <div class="heading-actions"><el-button v-if="fastUpload" type="primary" plain @click="openRegularUpload">快捷上传</el-button><el-button v-else-if="uploadOnly && fastAvailable" type="primary" plain :loading="fastOpening" @click="openFastUpload">高速上传</el-button><el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button></div>
    </header>

    <el-alert v-if="error" class="notice" :title="error" type="error" :closable="false" show-icon />
    <el-alert v-if="management && ownerUserId" class="notice owner-filter" :title="`正在管理 ${ownerUserName || `用户 ID ${ownerUserId}`} 的文件`" type="info" :closable="false" show-icon><template #default><el-button link type="primary" @click="clearOwnerFilter">查看全部用户文件</el-button></template></el-alert>
    <section v-if="quota && !management" class="quota-strip" aria-label="空间使用情况">
      <div><strong>{{ quota.groupName }}</strong><span>我的用量 {{ formatFileSize(quota.usedBytes) }} / {{ quota.storageBytes === 0 ? '不限' : formatFileSize(quota.storageBytes) }}</span></div>
      <el-progress :percentage="usage" :show-text="false" :stroke-width="6" />
      <span>单文件最大 {{ quota.maxFileBytes > 0 ? formatFileSize(quota.maxFileBytes) : '不限制' }}<template v-if="quota.reservedBytes"> · 上传中 {{ formatFileSize(quota.reservedBytes) }}</template></span>
      <span v-if="quota.sharedSpace">文件归当前账号管理，可自行查看和删除</span>
      <span v-if="quota.canPurchaseOverage">超额空间 ¥{{ (quota.overageCentsPerGib / 100).toFixed(2) }}/GiB · 余额 ¥{{ (quota.balanceCents / 100).toFixed(2) }}，上传前确认费用</span>
    </section>

    <div v-if="uploadOnly && canUpload" ref="dropArea" tabindex="0" class="upload-zone">
      <el-icon><UploadFilled /></el-icon>
      <div><strong>将文件拖到这里，或选择文件上传</strong><p>支持批量、拖放或粘贴文件；文件夹中的文件将分别上传。</p></div>
      <div class="upload-buttons">
        <el-button type="primary" :icon="Upload" @click="fileInput?.click()">选择文件</el-button>
        <el-button @click="folderInput?.click()">选择文件夹</el-button>
        <el-button v-if="!fastUpload && auth.hasPermi('pan:offline:create')" type="primary" plain :icon="Download" @click="offlineDialog?.open()">离线上传</el-button>
      </div>
      <input ref="fileInput" class="hidden-input" type="file" multiple aria-label="选择上传文件" @change="selectFiles" />
      <input ref="folderInput" class="hidden-input" type="file" multiple webkitdirectory directory aria-label="选择上传文件夹" @change="selectFiles" />
      <div class="delivery-preset" aria-label="上传交付设置">
        <el-select v-if="quota?.paidEntitlement" v-model="uploadPreset.visibility" aria-label="文件可见性"><el-option :label="'默认 · ' + visibilityLabel(quota.uploadDefaults?.visibility || 'public')" value="default" /><el-option label="仅自己可见" value="private" /><el-option label="仅链接访问" value="hidden" /><el-option label="公开展示" value="public" /></el-select><span v-else>免费存储：文件固定在公共列表展示</span>
        <div><el-input :disabled="uploadPreset.clearCode" v-model="uploadPreset.extractionCode" name="file-upload-access-code" type="password" show-password maxlength="32" :placeholder="quota?.uploadDefaults?.passwordRequired ? '已启用默认提取码，输入可替换' : '提取码（可选，4–32字符）'" aria-label="上传提取码" autocomplete="new-password" data-1p-ignore data-lpignore="true" data-form-type="other" :readonly="!codeInputActive" @focus="codeInputActive = true" />
        <el-checkbox v-if="quota?.uploadDefaults?.passwordRequired" v-model="uploadPreset.clearCode">本次不使用提取码</el-checkbox></div>
        <span>{{ quota?.paidEntitlement ? '付费会员支持异步审核：上传后立即可正常显示与下载，后台 AI 审核发现违规时才会拦截。' : '设置会在加入队列时固定；检测通过前始终不可预览或下载。' }}</span>
      </div>
    </div>

    <OfflineDialog v-if="uploadOnly && !fastUpload" ref="offlineDialog" @created="offlineQueued = true" />
    <el-alert v-if="uploadOnly && offlineQueued" class="notice" type="success" show-icon @close="offlineQueued = false">
      <template #title>离线任务已提交，保存后可在我的文件中查看。<el-button v-if="auth.hasPermi('pan:offline:list')" link type="primary" @click="router.push('/pan/offline')">查看离线任务</el-button></template>
    </el-alert>
    <el-card v-if="uploadOnly && queue.length" shadow="never" class="upload-card">
      <template #header><div class="card-heading"><strong>上传任务 <span class="secondary">{{ queue.filter(item => item.state === 'done').length }}/{{ queue.length }}</span></strong><div><el-button link :disabled="!queue.some(item => item.selected && item.fileId)" @click="copySelectedDeliveries">批量复制已选</el-button><el-button link @click="clearFinished">清除已完成</el-button></div></div></template>
      <p class="queue-hint">上传中断后，可以重试或重新选择同一文件继续上传。</p>
      <div v-for="item in queue" :key="item.key" class="upload-task">
        <div class="task-title"><strong :title="item.file.name">{{ item.file.name }}</strong><span>{{ formatFileSize(item.file.size) }} · {{ uploadLabels[item.state] }}</span></div>
        <el-progress :percentage="item.progress" :status="item.state === 'done' ? 'success' : item.state === 'error' ? 'exception' : item.state === 'paused' ? 'warning' : undefined" :stroke-width="6" />
        <p v-if="item.state === 'uploading'" class="task-transfer">{{ formatFileSize(item.transferredBytes || 0) }} / {{ formatFileSize(item.file.size) }}<template v-if="item.speedBps"> · {{ formatFileSize(item.speedBps) }}/s · 约 {{ etaText(item.etaSeconds) }}</template></p>
        <p v-if="item.message" class="task-message" :class="{ failure: item.state === 'error' }">{{ item.message }}</p>
        <section v-if="item.state === 'done' && item.fileId" class="delivery-result">
          <div class="delivery-heading"><el-checkbox v-model="item.selected">选择此结果</el-checkbox><span>{{ visibilityLabel(item.visibility || item.targetVisibility) }}<template v-if="item.passwordRequired"> · 需提取码</template></span></div>
          <SecuritySummary :summary="item.securitySummary" compact />
          <div class="delivery-actions"><a :href="item.detailUrl" target="_blank" rel="noopener">文件详情</a><a v-if="item.previewUrl" :href="item.previewUrl" target="_blank" rel="noopener">在线预览</a><a v-if="item.downloadUrl" :href="item.downloadUrl">下载文件</a><button type="button" @click="copyDelivery(item)">复制交付信息</button></div>
        </section>
        <div class="task-actions">
          <el-button v-if="['uploading','completing','queued'].includes(item.state)" link @click="pause(item)">暂停</el-button>
          <el-button v-if="['paused','error'].includes(item.state)" link type="primary" @click="resume(item)">{{ item.state === 'error' ? '重试' : '继续' }}</el-button>
          <el-button v-if="!['done','cancelled','cancelling'].includes(item.state)" link type="danger" @click="cancel(item)">取消上传</el-button>
        </div>
      </div>
    </el-card>

    <template v-if="!uploadOnly">
    <el-form :inline="true" class="search-form" @submit.prevent="search">
      <el-form-item label="文件搜索"><el-input v-model="filters.keyword" placeholder="名称、编号、MD5或类型" clearable maxlength="180" @keyup.enter="search" /></el-form-item>
      <el-form-item v-if="!route.path.endsWith('/recycle')" label="检测标签"><el-select v-model="filters.status" clearable placeholder="全部状态" @change="statusChanged">
        <el-option label="已通过" value="passed" /><el-option label="检测中" value="detecting" /><el-option label="审核中（全部未结案）" value="queued" /><el-option label="检测异常" value="retry_wait" /><el-option label="未通过" value="blocked" /><el-option v-if="management" label="回收站" value="trash" />
      </el-select></el-form-item>
      <el-form-item label="排序"><el-select v-model="filters.sort" aria-label="文件排序" @change="sortChanged"><el-option label="最近上传" value="latest" /><el-option label="最近30天下载最多" value="recent_downloads" /><el-option label="最早上传" value="oldest" /><el-option label="文件从大到小" value="size_desc" /><el-option label="文件从小到大" value="size_asc" /><el-option label="最近访问最多" value="active" /><el-option label="完整下载最多" value="downloads" /><el-option v-if="management" label="队列：下一个优先" value="queue_next" /><el-option v-if="management" label="队列：最后一个优先" value="queue_last" /></el-select></el-form-item>
      <el-form-item><el-button type="primary" :icon="Search" @click="search">搜索</el-button><el-button :icon="Refresh" @click="reset">重置</el-button></el-form-item>
    </el-form>

    <div class="file-toolbar">
      <div class="batch-buttons">
        <el-button v-if="selectionAllowed" class="mobile-select-all" plain :disabled="!selectableFiles.length || batchBusy" @click="togglePageSelection">{{ pageFullySelected ? '取消全选' : '全选本页' }}</el-button>
        <el-button v-if="myFiles && canUpload" type="primary" plain :disabled="!quota || loading" @click="quota && accessSettings?.open(quota)">上传默认设置</el-button>
        <el-button v-if="canBatchAccess" :disabled="!quota || !selected.length || batchBusy" @click="quota && selected.length && accessSettings?.open(quota, selected)">批量设置</el-button>
        <template v-if="deleteAllowed">
          <el-button v-if="trash" type="success" plain :icon="RefreshLeft" :disabled="!selected.length || batchBusy" @click="mutate('restore', selected)">恢复</el-button>
          <el-button type="danger" plain :icon="Delete" :disabled="!selected.length || batchBusy" @click="mutate(trash ? 'purge' : 'trash', selected)">{{ trash ? '彻底删除' : '移入回收站' }}</el-button>
          <el-button v-if="trash && !management" type="danger" text :disabled="!total || batchBusy" @click="emptyTrash">清空回收站</el-button>
        </template>
        <el-button v-if="canMaintainBatch" type="primary" plain :disabled="!selected.length || batchBusy" @click="openMaintenance">批量维护</el-button>
        <el-dropdown v-if="canReview" trigger="click" @command="openBatchReview"><el-button type="warning" plain :disabled="!selected.length || batchBusy">批量审核<el-icon class="el-icon--right"><ArrowDown /></el-icon></el-button><template #dropdown><el-dropdown-menu><el-dropdown-item command="approve">解封 / 人工通过</el-dropdown-item><el-dropdown-item command="block">封禁文件</el-dropdown-item><el-dropdown-item command="rescan">重新检测（排队）</el-dropdown-item></el-dropdown-menu></template></el-dropdown>
        <el-button v-if="canZip" :icon="Download" :disabled="!selected.length || batchBusy" @click="openZip">打包下载</el-button><el-button v-if="!management && zipIds.length && auth.hasPermi('pan:zip:list')" text @click="zipVisible = true">打包任务</el-button><span v-if="selected.length" class="secondary">已选择 {{ selected.length }} 项</span>
      </div>
      <span class="secondary">共 {{ total }} 个文件</span>
    </div>

    <el-alert v-if="batchFailures.length" class="notice" type="warning" :closable="true" @close="batchFailures = []" title="部分文件未处理成功" show-icon>
      <p v-for="failure in batchFailures" :key="failure.fileId" class="failure-detail">{{ failure.name }}：{{ failure.message }}</p>
    </el-alert>

    <el-table ref="table" v-loading="loading || batchBusy" class="desktop-table" :data="files" row-key="fileId" @selection-change="selectionChanged">
      <el-table-column v-if="selectionAllowed" type="selection" width="45" :selectable="selectable" />
      <el-table-column label="文件名称" min-width="220"><template #default="{ row }"><button type="button" class="file-name file-name-button" @click="openFileDetail(row)"><el-icon><Document /></el-icon><span :title="row.name">{{ row.name }}</span></button><div v-if="myFiles" class="access-summary">{{ visibilityLabel(row.visibility) }} · {{ row.passwordRequired ? '需提取码' : '无提取码' }}</div></template></el-table-column>
      <el-table-column label="大小" width="90"><template #default="{ row }">{{ formatFileSize(row.byteSize) }}</template></el-table-column>
      <el-table-column label="检测状态" min-width="240"><template #default="{ row }"><SecuritySummary v-if="row.securitySummary" :summary="row.securitySummary" :queue-ahead="row.queueAhead ?? row.queue_ahead" :eta-seconds="row.etaSeconds ?? row.eta_seconds" :details-button="!management" compact /><template v-else><el-tag :type="fileStatus(row).type" size="small">{{ fileStatus(row).label }}</el-tag><span v-if="queueStatusText(row)" class="queue-inline">{{ queueStatusText(row) }}</span></template><span v-if="management && row.queueRank" class="queue-inline">当前队列第 {{ row.queueRank }} 位</span></template></el-table-column>
      <el-table-column label="文件服务" min-width="110"><template #default="{ row }"><el-tag size="small" :type="row.storageProfile?.speedClass === 'high_speed' ? 'success' : 'info'">{{ row.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}</el-tag></template></el-table-column>
      <el-table-column v-if="management" label="上传来源" min-width="170"><template #default="{ row }"><div class="desktop-origin"><span>{{ row.uploadIp || '未记录' }}</span><small>{{ row.uploadIpLocation || (row.uploadIp ? '归属地查询中' : '历史文件') }}</small></div></template></el-table-column>
      <el-table-column v-if="management" label="上传者" min-width="150"><template #default="{ row }"><div v-if="row.userId" class="desktop-origin"><span>{{ row.uploaderName || row.uploaderUserName || '未命名用户' }}</span><small>ID: {{ row.userId }}<template v-if="row.uploaderUserName && row.uploaderUserName !== row.uploaderName"> · {{ row.uploaderUserName }}</template></small></div><span v-else>游客</span></template></el-table-column>
      <el-table-column :label="trash ? '删除时间' : '上传时间'" width="160"><template #default="{ row }">{{ formatTime(trash ? row.deletedAt : row.createdAt) }}</template></el-table-column>
      <el-table-column label="操作" :min-width="management ? 310 : 205"><template #default="{ row }"><div class="row-actions">
        <template v-if="trash"><el-button v-if="allowed('delete', row)" link type="primary" @click="mutate('restore', [row.fileId])">恢复</el-button><el-button v-if="allowed('delete', row)" link type="danger" @click="mutate('purge', [row.fileId])">彻底删除</el-button></template>
        <template v-else><el-button v-if="management && canReview" link type="primary" @click="openFileDetail(row)">详情/预览</el-button><el-tooltip content="检测通过后可下载" :disabled="mayDownload(row)"><span><el-button v-if="allowed('download', row)" link type="primary" :disabled="!mayDownload(row)" :loading="downloading.has(row.fileId)" @click="download(row)">下载</el-button></span></el-tooltip><el-button v-if="allowed('edit', row)" link type="primary" @click="openRename(row)">重命名</el-button><el-button v-if="allowed('edit', row)" link type="primary" @click="openLink(row)">外链设置</el-button><el-dropdown v-if="management && canReview" trigger="click" @command="reviewCommand(row, $event)"><el-button link type="primary">更多<el-icon class="el-icon--right"><ArrowDown /></el-icon></el-button><template #dropdown><el-dropdown-menu><el-dropdown-item command="approve">{{ row.securityStatus === 'blocked' ? '解封 / 人工通过' : '人工通过' }}</el-dropdown-item><el-dropdown-item command="block" divided>封禁</el-dropdown-item><el-dropdown-item command="rescan">重新检测</el-dropdown-item></el-dropdown-menu></template></el-dropdown><el-button v-if="allowed('delete', row)" link type="danger" @click="mutate('trash', [row.fileId])">删除</el-button></template>
      </div></template></el-table-column>
      <template #empty><el-empty :description="error ? '加载失败，请重试' : trash ? '回收站是空的' : filters.keyword || filters.status ? '没有找到匹配的文件' : '还没有文件，上传一个试试'" :image-size="75" /></template>
    </el-table>

    <div v-loading="loading || batchBusy" class="mobile-files">
      <el-empty v-if="!files.length" :description="error ? '加载失败，请重试' : trash ? '回收站是空的' : '没有找到文件'" :image-size="70" />
      <article v-for="file in files" :key="file.fileId" class="mobile-file">
        <div class="mobile-name"><el-checkbox v-if="selectionAllowed" :model-value="selected.includes(file.fileId)" :disabled="!selectable(file)" :aria-label="`选择 ${file.name}`" @change="value => toggleSelected(file.fileId, !!value)" /><el-icon><Document /></el-icon><button type="button" :title="file.name" @click="management && canReview ? openFileDetail(file) : undefined">{{ file.name }}</button></div>
        <div class="mobile-meta"><span>{{ formatFileSize(file.byteSize) }}</span><span>{{ formatTime(trash ? file.deletedAt : file.createdAt) }}</span></div>
        <div v-if="!file.securitySummary || management" class="mobile-status"><el-tag v-if="!file.securitySummary" size="small" :type="fileStatus(file).type">{{ fileStatus(file).label }}</el-tag><span v-if="!file.securitySummary && queueStatusText(file)" class="queue-inline">{{ queueStatusText(file) }}</span><span v-if="management" class="secondary">{{ file.userId ? `${file.uploaderName || file.uploaderUserName || '未命名用户'} · ID: ${file.userId}` : '游客上传' }}</span></div>
        <div v-if="myFiles" class="access-summary">{{ visibilityLabel(file.visibility) }} · {{ file.passwordRequired ? '需提取码' : '无提取码' }}</div>
        <SecuritySummary v-if="file.securitySummary" :summary="file.securitySummary" :queue-ahead="file.queueAhead ?? file.queue_ahead" :eta-seconds="file.etaSeconds ?? file.eta_seconds" :details-button="!management" compact class="mobile-security" />
        <p v-if="management && file.queueRank" class="secondary">当前队列第 {{ file.queueRank }} 位</p>
        <div v-if="file.storageProfile" class="storage-tags">
          <el-tag size="small" :type="file.storageProfile.speedClass === 'high_speed' ? 'success' : 'info'">{{ file.storageProfile.speedClass === 'high_speed' ? '高速文件' : '普通文件' }}</el-tag>
        </div>
        <div v-if="file.uploadIp" class="upload-origin"><span>上传 IP {{ file.uploadIp }}</span><span>{{ file.uploadIpLocation || '归属地查询中' }}</span></div>
        <div class="row-actions">
          <template v-if="trash"><el-button v-if="allowed('delete', file)" link type="primary" @click="mutate('restore', [file.fileId])">恢复</el-button><el-button v-if="allowed('delete', file)" link type="danger" @click="mutate('purge', [file.fileId])">彻底删除</el-button></template>
          <template v-else><el-button v-if="management && canReview" link type="primary" @click="openFileDetail(file)">详情/预览</el-button><el-button v-if="allowed('download', file)" link type="primary" :disabled="!mayDownload(file)" :loading="downloading.has(file.fileId)" @click="download(file)">下载</el-button><el-button v-if="allowed('edit', file)" link type="primary" @click="openRename(file)">重命名</el-button><el-button v-if="allowed('edit', file)" link type="primary" @click="openLink(file)">外链设置</el-button><el-button v-if="management && canReview" link type="warning" @click="reviewCommand(file,'rescan')">重新检测</el-button><el-button v-if="management && canReview" link type="danger" @click="reviewCommand(file,'block')">封禁</el-button><el-button v-if="allowed('delete', file)" link type="danger" @click="mutate('trash', [file.fileId])">删除</el-button></template>
        </div>
      </article>
    </div>

    <div class="file-pagination"><el-select v-model="pageSize" aria-label="每页文件数量" @change="search"><el-option v-for="size in [5,10,20,50,100,200]" :key="size" :label="`${size} 条/页`" :value="size" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next, jumper" background @current-change="load" /></div>

    <PanZipDialog v-model="zipVisible" :file-ids="zipIds" :can-create="auth.hasPermi('pan:zip:create')" :can-list="auth.hasPermi('pan:zip:list')" :can-download="auth.hasPermi('pan:zip:download')" />
    <ManagementFileBatch v-model="maintenanceVisible" :files="maintenanceFiles" @saved="load" />
    <ManagementFileDetail :management="management" v-model="detailVisible" :file="detailFile" @review="reviewCommand" />
    <AccessSettings ref="accessSettings" @saved="load" />
    <LinkDialog v-model="linkVisible" :file="linkTarget" @saved="load" />
    <el-dialog v-model="reviewVisible" :title="reviewTitle" width="min(560px, calc(100vw - 32px))" align-center append-to-body :close-on-click-modal="!reviewBusy" :close-on-press-escape="!reviewBusy">
      <p class="secondary">{{ reviewTargets.length }} 个文件将按顺序处理；重新检测只加入后台单任务审核队列，不会并发挤占扫描资源。</p>
      <el-alert v-if="reviewError" :title="reviewError" type="error" :closable="false" show-icon />
      <el-form label-position="top"><el-form-item label="操作说明（选填）"><el-input v-model="reviewReason" type="textarea" :rows="3" maxlength="500" show-word-limit placeholder="不填写时由系统自动记录操作类型" /></el-form-item></el-form>
      <template #footer><el-button :disabled="reviewBusy" @click="reviewVisible=false">取消</el-button><el-button :type="reviewAction === 'block' ? 'danger' : 'primary'" :loading="reviewBusy" @click="submitReviewQueue">确认处理</el-button></template>
    </el-dialog>
    <el-dialog v-model="renameVisible" title="重命名文件" width="min(480px, calc(100vw - 32px))" :close-on-click-modal="!renameBusy">
      <el-form label-position="top" @submit.prevent="saveRename"><el-form-item label="文件名称"><el-input v-model="renameName" maxlength="180" show-word-limit @keyup.enter="saveRename" /></el-form-item><p class="secondary">保留原文件扩展名，避免改变文件类型。</p></el-form>
      <template #footer><el-button :disabled="renameBusy" @click="renameVisible = false">取消</el-button><el-button type="primary" :loading="renameBusy" @click="saveRename">保存</el-button></template>
    </el-dialog>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, ElMessageBox, type ElTable } from 'element-plus'
import { ArrowDown, Delete, Document, Download, Refresh, RefreshLeft, Search, Upload, UploadFilled } from '@element-plus/icons-vue'
import auth from '@/plugins/auth'
import OfflineDialog from '../offline/OfflineDialog.vue'
import AccessSettings from './AccessSettings.vue'
import LinkDialog from './LinkDialog.vue'
import PanZipDialog from '@/components/PanZipDialog/index.vue'
import ManagementFileBatch from '@/components/ManagementFileBatch.vue'
import ManagementFileDetail from '@/components/ManagementFileDetail.vue'
import SecuritySummary from '@/components/SecuritySummary.vue'
import useUserStore from '@/store/modules/user'
import { batchPanFiles, cancelPanUpload, completePanUpload, createPanUpload, downloadPanFile, fileStatus, formatFileSize, getPanFiles, getPanQuota, getPanUpload, mayDownload, PanApiError, putPanPart, renamePanFile, type PanFile, type PanFileQuery, type PanQuota, type UploadDelivery, type UploadSession } from '@/api/pan'
import { formatPanTime } from '@/utils/pan-time'
import { uploadOnlineUrl } from '@/utils/pan-media'
import { moderationQueueText } from '@/utils/security-status'
import { fastUploadUrl, transferConfig } from '@/utils/pan-transfer'
import { errorMessage as moderationError, reviewFilesBatch, type FileReviewAction } from '@/api/pan-moderation'

const linkVisible = ref(false), linkTarget = ref<PanFile | null>(null), codeInputActive = ref(false)
function openLink(file: PanFile) { linkTarget.value = file; linkVisible.value = true }
const offlineDialog = ref<InstanceType<typeof OfflineDialog>>()
const offlineQueued = ref(false)
const route = useRoute(), router = useRouter()
const user = useUserStore()
const management = computed(() => route.path.startsWith('/manage/'))
const fastUpload = computed(() => route.path === '/fast-upload')
const uploadOnly = computed(() => route.path === '/pan/upload' || fastUpload.value)
const fastOpening = ref(false), fastAvailable = ref(false)
const filters = reactive({ keyword: '', status: '', sort: 'latest' as NonNullable<PanFileQuery['sort']> })
const ownerUserId=computed(()=>management.value&&/^\d+$/.test(String(route.query.userId||''))?Number(route.query.userId):0)
const ownerUserName=computed(()=>String(route.query.userName||'').slice(0,100))
function clearOwnerFilter(){void router.replace({path:route.path})}
const trash = computed(() => route.path.endsWith('/recycle') || filters.status === 'trash')
const files = ref<PanFile[]>([])
const quota = ref<PanQuota | null>(null)
const total = ref(0)
const page = ref(1)
const pageSize = ref(10)
const loading = ref(false)
const error = ref('')
const selected = ref<string[]>([])
const table = ref<InstanceType<typeof ElTable>>()
const batchBusy = ref(false)
const batchFailures = ref<{ fileId: string; name: string; message: string }[]>([])
const downloading = ref(new Set<string>())
const fileInput = ref<HTMLInputElement>()
const folderInput = ref<HTMLInputElement>()
const dropArea = ref<HTMLDivElement>()
const canUpload = computed(() => auth.hasPermi('pan:file:upload') && quota.value?.canUpload !== false)
const deleteAllowed = computed(() => auth.hasPermi(management.value ? 'pan:manage:file:delete' : 'pan:file:delete') && (management.value || quota.value?.canDelete !== false))
const zipVisible = ref(false), zipIds = ref<string[]>([])
const canZip = computed(() => !management.value && !trash.value && auth.hasPermi('pan:zip:create'))
const canMaintainBatch = computed(() => management.value && !trash.value && auth.hasPermi('pan:manage:file:edit'))
const canReview = computed(() => management.value && !trash.value && auth.hasPermi('pan:manage:moderation:review'))
const maintenanceVisible = ref(false), maintenanceFiles = ref<{fileId:string;name:string}[]>([])
function openMaintenance() { maintenanceFiles.value = files.value.filter(file => selected.value.includes(file.fileId)).map(file => ({fileId:file.fileId,name:file.name})); if (!maintenanceFiles.value.length || maintenanceFiles.value.length > 200) { ElMessage.warning('请选择1至200个文件'); return } maintenanceVisible.value = true }
const accessSettings = ref<InstanceType<typeof AccessSettings>>()
const myFiles = computed(() => !management.value && !trash.value && !uploadOnly.value)
const canBatchAccess = computed(() => myFiles.value && auth.hasPermi('pan:file:edit'))
const selectionAllowed = computed(() => canBatchAccess.value || deleteAllowed.value || canZip.value || canMaintainBatch.value || canReview.value)
const selectable = (file: PanFile) => (canBatchAccess.value && !file.deletedAt && String(file.userId) === String(user.id)) || (canReview.value && !file.deletedAt) || (canMaintainBatch.value && !file.deletedAt) || (deleteAllowed.value && allowed('delete', file)) || (canZip.value && String(file.userId) === String(user.id) && mayDownload(file))
const selectableFiles = computed(() => files.value.filter(selectable))
const pageFullySelected = computed(() => selectableFiles.value.length > 0 && selectableFiles.value.every(file => selected.value.includes(file.fileId)))
function togglePageSelection() {
  const ids = new Set(selectableFiles.value.map(file => file.fileId))
  selected.value = pageFullySelected.value ? selected.value.filter(id => !ids.has(id)) : [...new Set([...selected.value, ...ids])]
}
const detailVisible=ref(false),detailFile=ref<PanFile|null>(null)
function openFileDetail(file:PanFile){detailFile.value=file;detailVisible.value=true}
function queueStatusText(file:PanFile){return moderationQueueText(file.securityStatus,file.queueAhead??file.queue_ahead,file.etaSeconds??file.eta_seconds)}
const reviewVisible=ref(false),reviewBusy=ref(false),reviewTargets=ref<PanFile[]>([]),reviewAction=ref<FileReviewAction>('rescan'),reviewReason=ref(''),reviewError=ref('')
const reviewTitle=computed(()=>({approve:reviewTargets.value.some(file=>file.securityStatus==='blocked')?'解封并人工通过':'人工通过文件',block:'封禁文件',manual_review:'标记需进一步确认',rescan:'重新检测'} as Record<FileReviewAction,string>)[reviewAction.value])
async function quickApprove(file:PanFile){if(reviewBusy.value)return;reviewBusy.value=true;try{const result=await reviewFilesBatch([file.fileId],'approve','');if(result.failed.length)throw new Error(result.failed[0].message);detailVisible.value=false;ElMessage.success('文件已通过');await load()}catch(error){ElMessage.error(moderationError(error))}finally{reviewBusy.value=false}}
function reviewCommand(file:PanFile,action:unknown){if(!canReview.value)return;const value=String(action) as FileReviewAction;if(!['approve','block','manual_review','rescan'].includes(value))return;if(value==='approve'){void quickApprove(file);return}reviewTargets.value=[file];reviewAction.value=value;reviewReason.value=value==='rescan'?'管理员发起重新检测':'';reviewError.value='';reviewVisible.value=true}
function openBatchReview(action:unknown){if(!canReview.value||!selected.value.length)return;const value=String(action) as FileReviewAction;if(!['approve','block','manual_review','rescan'].includes(value))return;reviewTargets.value=files.value.filter(file=>selected.value.includes(file.fileId)).slice(0,200);reviewAction.value=value;reviewReason.value=value==='rescan'?'管理员批量发起重新检测':'';reviewError.value='';reviewVisible.value=true}
async function submitReviewQueue(){if(reviewBusy.value||reviewTargets.value.length===0)return;reviewBusy.value=true;reviewError.value='';try{const result=await reviewFilesBatch(reviewTargets.value.map(file=>file.fileId),reviewAction.value,reviewReason.value.trim());const failed=new Set(result.failed.map(item=>item.fileId));selected.value=selected.value.filter(id=>failed.has(id));if(result.failed.length){reviewError.value=`已顺序处理 ${result.succeeded.length} 项，失败 ${result.failed.length} 项：${result.failed.slice(0,3).map(item=>`${item.fileId} ${item.message}`).join('；')}`;ElMessage.warning('批量审核部分完成')}else{reviewVisible.value=false;detailVisible.value=false;ElMessage.success(reviewAction.value==='rescan'?`已将 ${result.succeeded.length} 个文件加入检测队列`:`已处理 ${result.succeeded.length} 个文件`)}await load()}catch(error){reviewError.value=moderationError(error)}finally{reviewBusy.value=false}}
function openZip() {
  const chosen = files.value.filter(file => selected.value.includes(file.fileId))
  if (!chosen.length || chosen.length > 50) { ElMessage.warning('请选择 1 至 50 个文件'); return }
  if (chosen.some(file => String(file.userId) !== String(user.id) || !mayDownload(file))) { ElMessage.warning('只能打包本人已通过检测的文件'); return }
  if (chosen.reduce((sum, file) => sum + Number(file.byteSize), 0) > 1024 ** 3) { ElMessage.warning('所选文件原始总量不能超过 1 GiB'); return }
  zipIds.value = chosen.map(file => file.fileId); zipVisible.value = true
}
const usage = computed(() => !quota.value?.storageBytes ? 0 : Math.min(100, Math.round((quota.value.usedBytes + quota.value.reservedBytes) / quota.value.storageBytes * 100)))
const message = (cause: unknown) => cause instanceof Error ? cause.message : '操作未完成，请重试'
const formatTime = (value?: string | null) => formatPanTime(value, false)
const allowed = (action: string, file: PanFile) => auth.hasPermi(`${String(file.userId) === String(user.id) ? 'pan:file' : 'pan:manage:file'}:${action}`) && (action !== 'delete' || String(file.userId) !== String(user.id) || quota.value?.canDelete !== false)
let loadVersion = 0
let alive = true

async function load() {
  const version = ++loadVersion
  loading.value = true
  error.value = ''
  const all = management.value
  const results = await Promise.allSettled([
    uploadOnly.value ? Promise.resolve({ rows: [] as PanFile[], total: 0 }) : getPanFiles({ pageNum: page.value, pageSize: pageSize.value, keyword: filters.keyword, status: trash.value ? 'trash' : filters.status, sort: filters.sort, ...(all ? { scope: 'all' as const, ...(ownerUserId.value ? { userId: ownerUserId.value } : {}) } : {}) }),
    all ? Promise.resolve(null) : getPanQuota()
  ])
  if (!alive || version !== loadVersion) return
  if (results[0].status === 'fulfilled') {
    files.value = results[0].value.rows
    total.value = results[0].value.total
    selected.value = []
    table.value?.clearSelection()
    if (!files.value.length && total.value > 0 && page.value > 1) {
      page.value = Math.max(1, Math.ceil(total.value / pageSize.value))
      void load()
      return
    }
  } else { files.value = []; error.value = message(results[0].reason) }
  if (results[1].status === 'fulfilled') { quota.value = results[1].value; if (!quota.value?.paidEntitlement) uploadPreset.visibility = 'default' }
  else if (!error.value) error.value = message(results[1].reason)
  loading.value = false
}
function search() { page.value = 1; void load() }
function statusChanged() { if (filters.status !== 'queued' && ['queue_next', 'queue_last'].includes(filters.sort)) filters.sort = 'latest'; search() }
function sortChanged() { if (['queue_next', 'queue_last'].includes(filters.sort)) filters.status = 'queued'; search() }
function reset() { filters.keyword = ''; filters.status = ''; filters.sort = 'latest'; search() }
function selectionChanged(rows: PanFile[]) { selected.value = rows.map(file => file.fileId) }
function toggleSelected(id: string, value: boolean) { selected.value = value ? [...new Set([...selected.value, id])] : selected.value.filter(selectedId => selectedId !== id) }

async function mutate(action: 'trash' | 'restore' | 'purge', ids: string[]) {
  if (!ids.length || batchBusy.value) return
  const chosen = [...ids]
  try {
    if (action !== 'restore') await ElMessageBox.confirm(action === 'purge' ? `彻底删除这 ${chosen.length} 个文件？删除后无法恢复。` : `将这 ${chosen.length} 个文件移入回收站？`, action === 'purge' ? '彻底删除' : '移入回收站', { type: 'warning', confirmButtonText: '确认', cancelButtonText: '取消' })
    batchBusy.value = true
    batchFailures.value = []
    const result = await batchPanFiles(action, chosen)
    batchFailures.value = result.failed.map(failure => ({ ...failure, name: files.value.find(file => file.fileId === failure.fileId)?.name || failure.fileId }))
    if (result.succeeded.length) ElMessage.success(`已${action === 'restore' ? '恢复' : action === 'purge' ? '彻底删除' : '移入回收站'} ${result.succeeded.length} 个文件`)
    if (result.failed.length) ElMessage.warning(`${result.failed.length} 个文件未处理成功，请查看详情`)
    await load()
  } catch (cause) { if (cause !== 'cancel' && cause !== 'close') ElMessage.error(message(cause)) }
  finally { batchBusy.value = false }
}
async function emptyTrash() {
  if (batchBusy.value || management.value) return
  try {
    await ElMessageBox.confirm('清空回收站中的所有文件？此操作无法恢复。', '清空回收站', { type: 'warning', confirmButtonText: '确认清空', cancelButtonText: '取消' })
    batchBusy.value = true
    batchFailures.value = []
    let deleted = 0
    const rounds = Math.ceil(total.value / 200) + 1
    for (let round = 0; round < rounds; round++) {
      const result = await batchPanFiles('emptyTrash', [])
      deleted += result.succeeded.length
      batchFailures.value.push(...result.failed.map(failure => ({ ...failure, name: failure.fileId })))
      if (result.failed.length || result.succeeded.length < result.batchLimit) break
    }
    ElMessage[batchFailures.value.length ? 'warning' : 'success'](`已清理 ${deleted} 个文件${batchFailures.value.length ? '，部分文件未处理成功' : ''}`)
    await load()
  } catch (cause) { if (cause !== 'cancel' && cause !== 'close') ElMessage.error(message(cause)) }
  finally { batchBusy.value = false }
}

const renameVisible = ref(false)
const renameBusy = ref(false)
const renameName = ref('')
const renameTarget = ref<PanFile | null>(null)
function openRename(file: PanFile) { renameTarget.value = file; renameName.value = file.name; renameVisible.value = true }
async function saveRename() {
  if (!renameTarget.value || renameBusy.value) return
  if (!renameName.value.trim()) { ElMessage.warning('请输入文件名称'); return }
  renameBusy.value = true
  try { await renamePanFile(renameTarget.value.fileId, renameName.value.trim()); renameVisible.value = false; ElMessage.success('文件已重命名'); await load() }
  catch (cause) { ElMessage.error(message(cause)) }
  finally { renameBusy.value = false }
}
async function download(file: PanFile) {
  if (!mayDownload(file) || downloading.value.has(file.fileId)) return
  downloading.value.add(file.fileId)
  try { await downloadPanFile(file); ElMessage.success('文件已准备下载') }
  catch (cause) { ElMessage.error(message(cause)) }
  finally { downloading.value.delete(file.fileId) }
}

type UploadState = 'queued' | 'uploading' | 'completing' | 'paused' | 'error' | 'done' | 'cancelling' | 'cancelled'
interface UploadItem extends Partial<UploadSession> { key: string; file: File; state: UploadState; progress: number; message: string; uploadId?: string; controller?: AbortController; extractionCode?: string; useDefaultVisibility?: boolean; expectPassword?: boolean; selected?: boolean; pollCount?: number; transferredBytes?: number; speedBps?: number; etaSeconds?: number; speedStartedAt?: number; speedStartedBytes?: number }
const queue = ref<UploadItem[]>([])
const uploadPreset = reactive({ visibility: 'default' as 'default'|'public'|'hidden'|'private', extractionCode: '', clearCode: false })
const uploadLabels: Record<UploadState, string> = { queued: '等待上传', uploading: '上传中', completing: '正在保存', paused: '已暂停', error: '上传失败', done: '上传成功', cancelling: '正在取消', cancelled: '已取消' }
const cacheKey = (file: File) => `rustpan.upload.${user.id}.${encodeURIComponent(file.name)}.${file.size}.${file.lastModified}`
function cachedId(file: File) { try { return localStorage.getItem(cacheKey(file)) || undefined } catch { return undefined } }
function remember(item: UploadItem) { try { if (item.uploadId) localStorage.setItem(cacheKey(item.file), item.uploadId) } catch { /* Upload still works when browser storage is unavailable. */ } }
function forget(item: UploadItem) { try { localStorage.removeItem(cacheKey(item.file)) } catch { /* No persisted state. */ } }
function addFiles(candidates: File[]) {
  if (!uploadOnly.value || !canUpload.value) return
  if (!quota.value) { ElMessage.warning('请等待上传设置加载完成'); return }
  const defaults = quota.value.uploadDefaults
  const visibility = uploadPreset.visibility === 'default' ? defaults?.visibility || 'public' : uploadPreset.visibility
  const code = defaults?.passwordRequired && uploadPreset.clearCode ? '' : uploadPreset.extractionCode || undefined
  let rejected = 0
  for (const file of candidates) {
    if (quota.value && quota.value.maxFileBytes > 0 && file.size > quota.value.maxFileBytes) { rejected++; continue }
    if (queue.value.some(item => cacheKey(item.file) === cacheKey(file) && !['done', 'cancelled'].includes(item.state))) continue
    queue.value.push({ key: cacheKey(file) + (queue.value.some(item => item.key === cacheKey(file)) ? `.${Date.now()}` : ''), file: markRaw(file), state: 'queued', progress: 0, message: '', uploadId: cachedId(file), targetVisibility: visibility, extractionCode: code, useDefaultVisibility: uploadPreset.visibility === 'default' && !!defaults?.visibility, expectPassword: code === undefined ? !!defaults?.passwordRequired : !!code })
  }
  if (rejected) ElMessage.warning(`${rejected} 个文件超过单文件大小限制，未加入上传队列`)
  void pump()
}
function selectFiles(event: Event) { const input = event.target as HTMLInputElement; addFiles(Array.from(input.files || [])); input.value = '' }
function dropFiles(event: DragEvent) { if (event.dataTransfer?.files.length) addFiles(Array.from(event.dataTransfer.files)) }
function pasteFiles(event: ClipboardEvent) {
  if (!uploadOnly.value || !canUpload.value || (event.target instanceof Element && event.target.closest('input, textarea, [contenteditable="true"], .el-dialog'))) return
  const clipboard = event.clipboardData; if (!clipboard) return
  const candidates = clipboard.files.length ? Array.from(clipboard.files) : Array.from(clipboard.items).filter(item => item.kind === 'file').map(item => item.getAsFile()).filter((file): file is File => !!file)
  if (!candidates.length) return
  event.preventDefault(); addFiles(candidates); ElMessage.info(`已读取 ${candidates.length} 个粘贴文件，进度与失败原因见上传任务`)
}

function clearFinished() { queue.value = queue.value.filter(item => !['done', 'cancelled'].includes(item.state)) }
function pause(item: UploadItem) { item.state = 'paused'; item.controller?.abort(); item.message = '重新选择同一文件也可以继续上传。' }
function resume(item: UploadItem) { item.state = 'queued'; item.message = ''; void pump() }
async function cancel(item: UploadItem) {
  item.state = 'cancelling'; item.controller?.abort()
  try { if (item.uploadId) { await cancelPanUpload(item.uploadId); const current = await getPanUpload(item.uploadId); if (current.fileId) { const removal = await batchPanFiles('trash', [current.fileId]); if (removal.failed.length) throw new Error('文件已保存，撤回失败：' + removal.failed[0].message) } } forget(item); item.state = 'cancelled'; item.message = ''; await load() }
  catch (cause) { item.state = 'error'; item.message = `取消失败：${message(cause)}` }
}
async function verifyResume(file: File, session: UploadSession) {
  if (!session.parts.length) return
  if (!crypto.subtle) throw new Error('当前浏览器无法校验续传文件，请取消任务后重新上传')
  for (const part of session.parts) {
    const bytes = await file.slice(part.partIndex * session.chunkBytes, part.partIndex * session.chunkBytes + part.byteSize).arrayBuffer()
    const digest = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)), byte => byte.toString(16).padStart(2, '0')).join('')
    if (digest !== part.sha256) throw new Error('选择的文件与原上传内容不同，请取消原任务后重新上传')
  }
}
async function retryPart(item: UploadItem, session: UploadSession, index: number, progress: (bytes:number)=>void) {
  const signal = item.controller!.signal
  const part = item.file.slice(index * session.chunkBytes, Math.min(item.file.size, (index + 1) * session.chunkBytes))
  for (let attempt = 0; ; attempt++) {
    if (signal.aborted) throw new DOMException('已暂停', 'AbortError')
    try {
      await putPanPart(session.uploadId, index, part, signal, bytes => {
        if (item.state !== 'uploading') return
        progress(bytes)
      })
      return
    } catch (cause) {
      if (signal.aborted || attempt >= 2 || !(cause instanceof PanApiError) || ![0, 408, 409, 429, 500, 502, 503, 504, 524].includes(cause.status)) throw cause
      progress(0)
      item.message = '上传暂时中断，正在重试分片…'
      await new Promise(resolve => setTimeout(resolve, (attempt + 1) * 1500))
    }
  }
}
async function createWithBudget(file: File, item: UploadItem): Promise<UploadSession> {
  const current = await getPanQuota(); quota.value = current
  const used = current.usedBytes + current.reservedBytes
  const extra = current.storageBytes > 0 ? Math.max(0, used + file.size - current.storageBytes) - Math.max(0, used - current.storageBytes) : 0
  if (extra > 0 && !current.canPurchaseOverage) throw new Error('可用空间不足，请清理文件或购买有效付费套餐')
  const maximum = Math.round(extra / 1024 ** 3 * current.overageCentsPerGib)
  if (maximum > 0) {
    if (maximum > current.balanceCents) throw new Error('余额不足以支付新增超额空间，请先充值')
    try { await ElMessageBox.confirm(`“${file.name}”预计新增空间费用 ¥${(maximum / 100).toFixed(2)}，按 ¥${(current.overageCentsPerGib / 100).toFixed(2)}/GiB 计费。只在文件保存成功时扣费，本次最多扣此金额。`, '确认上传费用', { confirmButtonText: '确认费用并上传', cancelButtonText: '暂不上传', type: 'warning' }) }
    catch { throw new Error('已取消费用确认，未创建上传或扣款') }
  }
  return createPanUpload(file, maximum, { visibility: item.useDefaultVisibility ? undefined : item.targetVisibility || 'private', extractionCode: item.extractionCode })
}
function applyDelivery(item: UploadItem, result: UploadSession | UploadDelivery) { Object.assign(item, { fileId: result.fileId || undefined, securityStatus: result.securityStatus, securitySummary: result.securitySummary, targetVisibility: ('targetVisibility' in result && result.targetVisibility) || item.targetVisibility, visibility: result.visibility, passwordRequired: result.passwordRequired, detailUrl: result.detailUrl, downloadUrl: result.downloadUrl, previewUrl: uploadOnlineUrl(item.file.name, result.previewUrl), chargedCents: result.chargedCents }) }
function deliveryStatus(status?: string) { return ({ pending:'待检测',processing:'检测中',manual_review:'可能有风险',normal:'已通过',approved:'已通过',blocked:'未通过' } as Record<string,string>)[status || ''] || '待确认' }
function visibilityLabel(value?: string) { return ({paused:'已暂停',private:'仅自己可见',hidden:'仅链接访问',public:'公开展示'} as Record<string,string>)[value || ''] || '交付范围待确认' }
function deliveryText(item: UploadItem) { const lines=[item.file.name,`审核状态：${item.securitySummary?.displayStatus || deliveryStatus(item.securityStatus)}`,`可见性：${visibilityLabel(item.visibility || item.targetVisibility)}`,item.detailUrl ? `详情：${item.detailUrl}` : '']; if(item.previewUrl)lines.push(`预览：${item.previewUrl}`,`HTML：<a href="${item.previewUrl}">${item.file.name}</a>`,`UBB：[url=${item.previewUrl}]${item.file.name}[/url]`);if(item.downloadUrl)lines.push(`下载：${item.downloadUrl}`);return lines.filter(Boolean).join('\n') }
async function writeText(value:string){try{await navigator.clipboard.writeText(value);ElMessage.success('交付信息已复制')}catch{await ElMessageBox.alert(`<textarea style="width:100%;height:180px">${value.replaceAll('&','&amp;').replaceAll('<','&lt;')}</textarea>`,'请手动复制',{dangerouslyUseHTMLString:true})}}
function copyDelivery(item: UploadItem){void writeText(deliveryText(item))}
function copySelectedDeliveries(){const text=queue.value.filter(item=>item.selected&&item.fileId).map(deliveryText).join('\n\n');if(text)void writeText(text)}
function scheduleStatus(item:UploadItem){if(!alive||!item.uploadId||(!['pending','processing'].includes(item.securityStatus || '')&&!item.securitySummary?.asyncModeration)||(item.pollCount||0)>=75)return;item.pollCount=(item.pollCount||0)+1;window.setTimeout(async()=>{if(!alive||item.state!=='done'||!item.uploadId)return;try{const current=await getPanUpload(item.uploadId);applyDelivery(item,current);scheduleStatus(item)}catch{/* The result remains usable; manual refresh is still available. */}},8000)}
async function upload(item: UploadItem) {
  item.state = 'uploading'; item.message = ''; item.controller = markRaw(new AbortController()); item.speedStartedAt = undefined; item.speedStartedBytes = undefined; item.speedBps = 0; item.etaSeconds = undefined
  try {
    let session: UploadSession
    if (item.uploadId) {
      try { session = await getPanUpload(item.uploadId) }
      catch (cause) { if (!(cause instanceof PanApiError) || ![404, 410].includes(cause.status)) throw cause; forget(item); item.uploadId = undefined; session = await createWithBudget(item.file,item) }
      if (session.status === 'open' && (session.targetVisibility !== item.targetVisibility || !!session.passwordRequired !== item.expectPassword)) {
        throw new Error('原上传任务的访问设置不同，请取消后重新选择文件')
      }
    } else session = await createWithBudget(item.file,item)
    item.uploadId = session.uploadId; remember(item)
    if (item.controller.signal.aborted) {
      if (['cancelled', 'cancelling'].includes(item.state)) { await cancelPanUpload(session.uploadId); forget(item) }
      return
    }
    if (session.status === 'completed' || session.status === 'complete') { applyDelivery(item,session); item.state = 'done'; item.progress = 100; item.transferredBytes = item.file.size; item.message = '文件已保存；下方只显示当前授权允许的链接。'; forget(item);scheduleStatus(item);return }
    if (session.status !== 'open') throw new Error('原上传任务已取消或过期，请取消此任务后重新选择文件')
    await verifyResume(item.file, session)
    const received = new Set(session.parts.map(part => part.partIndex)),pending=Array.from({length:session.partCount},(_,index)=>index).filter(index=>!received.has(index))
    let completed = session.parts.reduce((sum, part) => sum + part.byteSize, 0),cursor=0;const inFlight=new Map<number,number>()
    const updateProgress=()=>{const transferred=completed+[...inFlight.values()].reduce((sum,value)=>sum+value,0),now=performance.now();item.transferredBytes=transferred;item.progress=Math.min(99,Math.round(transferred/Math.max(1,item.file.size)*100));if(!item.speedStartedAt||item.speedStartedBytes===undefined){item.speedStartedAt=now;item.speedStartedBytes=completed}const elapsed=Math.max(.25,(now-item.speedStartedAt)/1000),measured=Math.max(0,transferred-item.speedStartedBytes)/elapsed;if(measured>0){item.speedBps=item.speedBps?item.speedBps*.65+measured*.35:measured;item.etaSeconds=Math.ceil(Math.max(0,item.file.size-transferred)/item.speedBps)}}
    item.transferredBytes=completed
    const controller = item.controller
    const worker=async()=>{while(!controller.signal.aborted&&cursor<pending.length){const index=pending[cursor++];await retryPart(item,session,index,bytes=>{inFlight.set(index,bytes);updateProgress()});inFlight.delete(index);completed+=Math.min(session.chunkBytes,item.file.size-index*session.chunkBytes);item.message='';updateProgress()}}
    const workers = Array.from({length:Math.min(session.partConcurrency||1,pending.length)},worker)
    try { await Promise.all(workers) }
    catch (cause) {
      controller.abort()
      await Promise.allSettled(workers)
      throw cause
    }
    if (item.controller.signal.aborted) throw new DOMException('已暂停', 'AbortError')
    item.state = 'completing'
    const result = await completePanUpload(session.uploadId, item.controller.signal)
    applyDelivery(item,result);item.state = 'done'; item.progress = 100; item.transferredBytes = item.file.size; item.message = `文件已保存；下方只显示当前授权允许的链接。${result.chargedCents ? `本次空间费用 ¥${(result.chargedCents / 100).toFixed(2)}。` : ''}`; forget(item);scheduleStatus(item)
  } catch (cause) {
    if (['paused', 'cancelling', 'cancelled'].includes(item.state)) return
    item.state = 'error'; item.message = message(cause)
  } finally { item.controller = undefined; if (alive) await load() }
}
function etaText(seconds?: number) { if (!seconds || seconds < 1) return '即将完成'; if (seconds < 60) return `${seconds} 秒`; return `${Math.ceil(seconds / 60)} 分钟` }
async function openFastUpload() {
  fastOpening.value = true
  try {
    location.assign((await fastUploadUrl()).href)
  } catch (cause) { ElMessage.warning(message(cause)); fastOpening.value = false }
}
async function openRegularUpload() {
  const config = await transferConfig()
  location.assign(`${config.siteBaseUrl || location.origin}/admin/pan/upload?quick=1`)
}
let activeUploads = 0
async function pump() { while(alive&&activeUploads<2){const item=queue.value.find(candidate=>candidate.state==='queued');if(!item)return;activeUploads++;void upload(item).finally(()=>{activeUploads--;void pump()})} }
watch(() => route.fullPath, () => { filters.keyword = ''; filters.status = ''; filters.sort = 'latest'; page.value = 1; pageSize.value = management.value ? 5 : 10; void load() })
onMounted(async () => { document.addEventListener('paste', pasteFiles); const config = await transferConfig(); fastAvailable.value = !!config.uploadBaseUrl && config.uploadBaseUrl !== location.origin; await load(); if (route.query.upload === '1') { await nextTick(); dropArea.value?.focus() } })
onBeforeUnmount(() => { document.removeEventListener('paste', pasteFiles); alive = false; loadVersion++; for (const item of queue.value) if (['uploading', 'completing'].includes(item.state)) pause(item) })
</script>

<style scoped lang="scss">
.files-page { color: var(--el-text-color-primary); }
.page-heading, .card-heading { display: flex; justify-content: space-between; align-items: center; gap: 16px; }
.page-heading { margin-bottom: 20px; }
h1 { margin: 0 0 8px; font-size: 23px; font-weight: 600; }
.page-heading p { margin: 0; font-size: 14px; color: var(--el-text-color-secondary); line-height: 1.6; }
.heading-actions { display: flex; gap: 8px; flex-shrink: 0; }
.heading-actions .el-button { margin-left: 0; }
.secondary, .queue-hint { font-size: 13px; color: var(--el-text-color-secondary); }
.notice { margin-bottom: 16px; }
.quota-strip { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 24px; padding: 16px; margin-bottom: 18px; border: 1px solid var(--el-border-color-lighter); border-radius: 4px; background: var(--el-bg-color); font-size: 13px; color: var(--el-text-color-secondary); }
.quota-strip strong { color: var(--el-text-color-primary); margin-right: 12px; }
.quota-strip .el-progress { width: 150px; }
.upload-zone { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 16px; padding: 22px; margin-bottom: 18px; border: 1px dashed var(--el-color-primary-light-5); border-radius: 12px; background: var(--el-color-primary-light-9); }
.upload-zone:focus { outline: 2px solid var(--el-color-primary); outline-offset: 2px; }
.upload-zone > .el-icon { color: var(--el-color-primary); font-size: 35px; }
.upload-zone strong { font-size: 14px; font-weight: 500; }
.upload-zone p { margin: 7px 0 0; color: var(--el-text-color-secondary); font-size: 12px; }
.upload-buttons { margin-left: auto; display: flex; gap: 8px; }
.upload-buttons .el-button { margin-left: 0; }
.delivery-preset { grid-column: 1 / -1; width: 100%; display: grid; grid-template-columns: 180px minmax(220px, 340px) 1fr; gap: 10px; align-items: center; padding-top: 14px; border-top: 1px solid var(--el-border-color-lighter); }
.delivery-preset > span { font-size: 12px; color: var(--el-text-color-secondary); }
.hidden-input { display: none; }
.upload-card { margin-bottom: 18px; }
.queue-hint { margin-top: 0; line-height: 1.6; }
.upload-card :deep(.el-card__body) { display: grid; gap: 12px; }
.upload-task { padding: 14px; border: 1px solid var(--el-border-color-lighter); border-radius: 10px; background: var(--el-bg-color); }
.task-title { display: flex; justify-content: space-between; gap: 12px; margin-bottom: 9px; }
.task-title strong { font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.task-title span { flex-shrink: 0; font-size: 12px; color: var(--el-text-color-secondary); }
.task-message { margin: 5px 0 0; font-size: 12px; color: var(--el-text-color-secondary); line-height: 1.6; overflow-wrap: anywhere; }
.task-transfer { margin: 6px 0 0; font-size: 12px; color: var(--el-color-primary); font-variant-numeric: tabular-nums; }
.task-message.failure { color: var(--el-color-danger); }
.task-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 7px; }
.task-actions .el-button { margin-left: 0; }
.delivery-result { display: grid; gap: 10px; margin-top: 12px; padding: 12px; border: 1px solid var(--el-border-color-lighter); background: var(--el-fill-color-lighter); border-radius: 9px; font-size: 12px; }
.delivery-heading { display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--el-text-color-secondary); }
.delivery-actions { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; padding-top: 10px; border-top: 1px solid var(--el-border-color-lighter); }
.delivery-actions a, .delivery-actions button { min-height: 32px; display: inline-flex; align-items: center; justify-content: center; padding: 5px 8px; border: 1px solid var(--el-border-color); border-radius: 7px; background: var(--el-bg-color); color: var(--el-color-primary); font: inherit; text-decoration: none; cursor: pointer; }
.delivery-actions a:hover, .delivery-actions button:hover { border-color: var(--el-color-primary-light-5); background: var(--el-color-primary-light-9); }
.search-form { padding-top: 3px; }
.search-form :deep(.el-input), .search-form :deep(.el-select) { width: 220px; }
.access-summary { margin: 4px 0 0 24px; color: var(--el-text-color-secondary); font-size: 12px; line-height: 1.5; }
.file-toolbar { display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 12px; }
.batch-buttons { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
.batch-buttons .el-button { margin-left: 0; }
.mobile-select-all { display: none; }
.file-name { display: flex; align-items: center; gap: 9px; min-width: 0; }
.file-name-button { width: 100%; padding: 0; border: 0; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; }
.file-name-button:hover { color: var(--el-color-primary); }
.file-name .el-icon, .mobile-name .el-icon { color: var(--el-color-primary); font-size: 20px; flex-shrink: 0; }
.file-name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.row-actions { display: flex; gap: 14px; align-items: center; flex-wrap: wrap; }
.row-actions .el-button { margin-left: 0; }
.queue-inline { margin-left: 8px; color: var(--el-text-color-secondary); font-size: 12px; line-height: 1.35; }
.file-pagination { display: flex; justify-content: flex-end; align-items: center; gap: 12px; margin-top: 20px; }
.file-pagination .el-select { width: 116px; flex-shrink: 0; }
.failure-detail { margin: 5px 0; overflow-wrap: anywhere; }
.mobile-files { display: none; }
.files-page.is-management { padding-top: 12px; padding-bottom: 14px; }
.is-management .page-heading { margin-bottom: 10px; }
.is-management .page-heading h1 { margin-bottom: 3px; font-size: 21px; }
.is-management .page-heading p { font-size: 12px; line-height: 1.4; }
.is-management .search-form { display: flex; align-items: flex-end; flex-wrap: wrap; gap: 0 10px; padding-top: 0; margin-bottom: 0; }
.is-management .search-form :deep(.el-form-item) { margin: 0 0 8px; }
.is-management .search-form :deep(.el-form-item__label) { padding-right: 7px; font-size: 13px; }
.is-management .search-form :deep(.el-input), .is-management .search-form :deep(.el-select) { width: 205px; }
.is-management .file-toolbar { gap: 8px; margin-bottom: 7px; }
.is-management .batch-buttons { gap: 6px; }
.is-management :deep(.desktop-table .el-table__cell) { padding: 5px 0; }
.is-management :deep(.desktop-table .cell) { line-height: 1.35; }
.is-management .file-name { gap: 7px; }
.is-management .file-name .el-icon { font-size: 18px; }
.is-management .row-actions { flex-wrap: nowrap; gap: 7px; }
.is-management .file-pagination { margin-top: 12px; }
:global(html.dark .files-page .upload-zone) { background: var(--el-fill-color-light); border-color: var(--el-color-primary); }
@media (max-width: 767px) {
  .page-heading { align-items: flex-start; }
  h1 { font-size: 21px; }
  .page-heading .el-button { flex-shrink: 0; }
  .quota-strip { gap: 10px; padding: 12px; }
  .quota-strip .el-progress { width: 100%; }
  .upload-zone { grid-template-columns: 1fr; padding: 16px; gap: 12px; }
  .upload-zone > .el-icon { display: none; }
  .upload-buttons { flex-wrap: wrap; margin-left: 0; width: 100%; margin-top: 2px; }
  .upload-buttons .el-button { flex: 1 0 auto; }
  .delivery-preset { grid-column: 1; grid-template-columns: 1fr; padding-top: 12px; }
  .search-form :deep(.el-form-item) { margin-right: 0; width: 100%; }
  .search-form :deep(.el-form-item__content) { flex: 1; min-width: 0; }
  .search-form :deep(.el-input), .search-form :deep(.el-select) { width: 100%; }
  .is-management .search-form :deep(.el-input), .is-management .search-form :deep(.el-select) { width: 100%; }
  .desktop-table { display: none; }
  .mobile-select-all { display: inline-flex; }
  .mobile-files { display: grid; gap: 8px; width:100%; min-width:0; overflow:visible; }
  .mobile-file { box-sizing:border-box; width:100%; min-width:0; max-width:100%; overflow:hidden; padding:12px; border:1px solid var(--rp-border); border-radius:12px; background:var(--rp-surface); box-shadow:0 4px 14px rgba(23,35,61,.035); }
  .mobile-name { display: flex; gap: 9px; align-items: center; }
  .mobile-name strong { font-size: 14px; font-weight: 500; overflow-wrap: anywhere; min-width: 0; }
  .mobile-name button { min-width: 0; padding: 0; border: 0; background: transparent; color: inherit; font: inherit; font-weight: 500; text-align: left; overflow-wrap: anywhere; cursor: pointer; }
  .mobile-name .el-checkbox { height: 24px; margin-right: 0; }
  .mobile-meta, .mobile-status { display: flex; justify-content: flex-start; flex-wrap: wrap; gap: 5px 10px; align-items: center; margin: 8px 0 0 29px; font-size: 12px; color: var(--el-text-color-secondary); }
  .mobile-meta span + span::before { content: '·'; margin-right: 12px; color: var(--el-text-color-placeholder); }
  .mobile-security { box-sizing:border-box; width:calc(100% - 29px); min-width:0; margin:8px 0 0 29px; padding:7px 9px; border-radius:8px; background:var(--el-fill-color-lighter); }
  .mobile-security :deep(.compact-description) { display:-webkit-box; flex-basis:100%; width:100%; overflow:hidden; white-space:normal; overflow-wrap:anywhere; -webkit-box-orient:vertical; -webkit-line-clamp:3; font-size:12px!important; font-weight:400; line-height:1.55; }
  .mobile-security :deep(.el-button) { margin-left: auto; }
  .mobile-file .row-actions { min-width:0; margin:9px 0 0 29px; padding-top:8px; border-top:1px solid var(--rp-border-soft); gap:4px 14px; flex-wrap:wrap; }
  .is-management .mobile-file .row-actions { flex-wrap: wrap; }
  .file-pagination { justify-content: space-between; gap: 4px; flex-wrap: wrap; }
  .file-pagination .el-select { width: 106px; }
  .file-pagination :deep(.el-pagination) { padding: 2px 0; }
  .file-pagination :deep(.number), .file-pagination :deep(.btn-prev), .file-pagination :deep(.btn-next) { min-width: 27px; margin: 0 2px; }
  .task-title { flex-direction: column; gap: 5px; }
  .card-heading { align-items: flex-start; }
  .card-heading > div { display: flex; flex-direction: column; align-items: flex-end; }
  .delivery-actions { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .files-page:not(.is-management) .upload-zone { min-height: 330px; align-content: center; }
}
.storage-tags,.upload-origin{display:flex;align-items:center;flex-wrap:wrap;gap:6px 9px;margin:8px 0 0 29px;font-size:11px;line-height:1.55;color:var(--el-text-color-secondary)}
.upload-origin span+span::before{content:'·';margin-right:9px;color:var(--el-text-color-placeholder)}
.desktop-storage,.desktop-origin{display:grid;gap:4px;min-width:0}.desktop-storage>span{display:flex;gap:5px;flex-wrap:wrap}.desktop-storage small,.desktop-origin small{color:var(--el-text-color-secondary);line-height:1.45;overflow-wrap:anywhere}
</style>
