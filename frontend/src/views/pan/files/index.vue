<template>
  <div class="app-container files-page" :class="{ 'is-management': management }" @dragover.prevent @drop.prevent="dropFiles">
    <header class="page-heading">
      <div><h1>{{ fastUpload ? '高速上传' : uploadOnly ? '文件上传' : management ? '文件管理' : trash ? '回收站' : '我的文件' }}</h1><p v-if="headline">{{ headline }}</p></div>
      <div class="heading-actions">
        <el-button v-if="fastUpload" @click="openRegularUpload">快捷上传</el-button>
        <el-button v-else-if="uploadOnly && fastAvailable" :loading="fastOpening" @click="openFastUpload">高速上传</el-button>
        <el-button v-if="myFiles && canUpload" :disabled="!quota || loading" @click="quota && accessSettings?.open(quota)"><WyIcon :d="iSettings" /><span class="wide-text">上传默认设置</span></el-button>
        <el-button v-if="trash && !management && deleteAllowed" type="danger" plain :disabled="!total || batchBusy" @click="emptyTrash">清空回收站</el-button>
        <el-button v-if="myFiles && canUpload" type="primary" @click="router.push('/pan/upload')"><WyIcon :d="iUpload" /><span>上传文件</span></el-button>
      </div>
    </header>

    <el-alert v-if="error" class="notice" :title="error" type="error" :closable="false" show-icon />
    <el-alert v-if="management && ownerUserId" class="notice owner-filter" :title="`正在管理 ${ownerUserName || `用户 ID ${ownerUserId}`} 的文件`" type="info" :closable="false" show-icon><template #default><el-button link type="primary" @click="clearOwnerFilter">查看全部用户文件</el-button></template></el-alert>

    <div v-if="uploadOnly && canUpload" class="upload-layout">
      <div ref="dropArea" tabindex="0" class="upload-zone">
        <span class="kind-tile"><WyIcon :d="iUpload" /></span>
        <strong>将文件拖到这里，或选择文件上传</strong>
        <p>支持批量、拖放或粘贴文件；文件夹中的文件将分别上传。</p>
        <div class="upload-buttons">
          <el-button type="primary" @click="fileInput?.click()"><WyIcon :d="iPlus" /><span>选择文件</span></el-button>
          <el-button @click="folderInput?.click()"><WyIcon :d="iFolder" /><span>选择文件夹</span></el-button>
          <el-button v-if="!fastUpload && auth.hasPermi('pan:offline:create')" @click="offlineDialog?.open()"><WyIcon :d="iLink" /><span>离线上传</span></el-button>
        </div>
        <input ref="fileInput" class="hidden-input" type="file" multiple aria-label="选择上传文件" @change="selectFiles" />
        <input ref="folderInput" class="hidden-input" type="file" multiple webkitdirectory directory aria-label="选择上传文件夹" @change="selectFiles" />
      </div>
      <aside class="upload-settings" aria-label="上传交付设置">
        <h2>上传设置</h2>
        <div class="setting-field"><span>谁可以看到</span>
          <el-select v-if="quota?.paidEntitlement" v-model="uploadPreset.visibility" aria-label="文件可见性"><el-option :label="'默认 · ' + visibilityLabel(quota.uploadDefaults?.visibility || 'public')" value="default" /><el-option label="仅自己可见" value="private" /><el-option label="仅链接访问" value="hidden" /><el-option label="公开展示" value="public" /></el-select>
          <b v-else>免费存储：文件固定在公共列表展示</b></div>
        <div class="setting-field"><span>提取码</span><el-input :disabled="uploadPreset.clearCode" v-model="uploadPreset.extractionCode" name="file-upload-access-code" type="password" show-password maxlength="32" :placeholder="quota?.uploadDefaults?.passwordRequired ? '已启用默认提取码，输入可替换' : '提取码（可选，4–32字符）'" aria-label="上传提取码" autocomplete="new-password" data-1p-ignore data-lpignore="true" data-form-type="other" :readonly="!codeInputActive" @focus="codeInputActive = true" />
          <el-checkbox v-if="quota?.uploadDefaults?.passwordRequired" v-model="uploadPreset.clearCode">本次不使用提取码</el-checkbox></div>
        <p class="setting-note">{{ quota?.paidEntitlement ? '付费会员支持异步审核：上传后立即可正常显示与下载，后台 AI 审核发现违规时才会拦截。' : '设置会在加入队列时固定；检测通过前始终不可预览或下载。' }}</p>
        <div v-if="quota" class="quota-block" aria-label="空间使用情况">
          <div><span>{{ quota.groupName }}</span><b>{{ formatFileSize(quota.usedBytes) }} / {{ quota.storageBytes === 0 ? '不限' : formatFileSize(quota.storageBytes) }}</b></div>
          <el-progress :percentage="usage" :show-text="false" :stroke-width="6" />
          <p>单文件最大 {{ quota.maxFileBytes > 0 ? formatFileSize(quota.maxFileBytes) : '不限制' }}<template v-if="quota.reservedBytes"> · 上传中 {{ formatFileSize(quota.reservedBytes) }}</template></p>
          <p v-if="quota.sharedSpace">文件归当前账号管理，可自行查看和删除</p>
          <p v-if="quota.canPurchaseOverage">超额空间 ¥{{ (quota.overageCentsPerGib / 100).toFixed(2) }}/GiB · 余额 ¥{{ (quota.balanceCents / 100).toFixed(2) }}，上传前确认费用</p>
        </div>
      </aside>
    </div>
    <el-card v-else-if="uploadOnly && quota" shadow="never"><el-empty description="当前账号暂时不能上传文件，可联系管理员开通" :image-size="80" /></el-card>

    <OfflineDialog v-if="uploadOnly && !fastUpload" ref="offlineDialog" @created="offlineQueued = true" />
    <el-alert v-if="uploadOnly && offlineQueued" class="notice" type="success" show-icon @close="offlineQueued = false">
      <template #title>离线任务已提交，保存后可在我的文件中查看。<el-button v-if="auth.hasPermi('pan:offline:list')" link type="primary" @click="router.push('/pan/offline')">查看离线任务</el-button></template>
    </el-alert>
    <section v-if="uploadOnly && queue.length" class="files-card upload-card">
      <header class="card-heading"><h2>上传任务 <span class="secondary">{{ queue.filter(item => item.state === 'done').length }}/{{ queue.length }}</span></h2><div><el-button link type="primary" :disabled="!queue.some(item => item.selected && item.fileId)" @click="copySelectedDeliveries">批量复制已选</el-button><el-button link type="primary" @click="clearFinished">清除已完成</el-button></div></header>
      <p class="queue-hint">上传中断后，可以重试或重新选择同一文件继续上传。</p>
      <div v-for="item in queue" :key="item.key" class="upload-task">
        <FileTile :name="item.file.name" :size="42" />
        <div class="task-main">
          <div class="task-title"><strong :title="item.file.name">{{ item.file.name }}</strong><span>{{ uploadLabels[item.state] }}<template v-if="!['done', 'cancelled'].includes(item.state)"> · {{ item.progress }}%</template></span></div>
          <el-progress v-if="item.state !== 'done'" :percentage="item.progress" :status="item.state === 'error' ? 'exception' : item.state === 'paused' ? 'warning' : undefined" :show-text="false" :stroke-width="5" />
          <p class="task-transfer">{{ item.state === 'uploading' ? `${formatFileSize(item.transferredBytes || 0)} / ` : '' }}{{ formatFileSize(item.file.size) }}<template v-if="item.state === 'uploading' && item.speedBps"> · {{ formatFileSize(item.speedBps) }}/s · 约 {{ etaText(item.etaSeconds) }}</template></p>
          <p v-if="item.message" class="task-message" :class="{ failure: item.state === 'error' }">{{ item.message }}</p>
        </div>
        <div class="task-actions">
          <el-button v-if="['uploading','completing','queued'].includes(item.state)" link type="primary" @click="pause(item)">暂停</el-button>
          <el-button v-if="['paused','error'].includes(item.state)" link type="primary" @click="resume(item)">{{ item.state === 'error' ? '重试' : '继续' }}</el-button>
          <el-button v-if="!['done','cancelled','cancelling'].includes(item.state)" link type="danger" @click="cancel(item)">取消上传</el-button>
        </div>
        <section v-if="item.state === 'done' && item.fileId" class="delivery-result">
          <div class="delivery-heading"><el-checkbox v-model="item.selected">选择此结果</el-checkbox><span>{{ visibilityLabel(item.visibility || item.targetVisibility) }}<template v-if="item.passwordRequired"> · 需提取码</template></span></div>
          <SecuritySummary :summary="item.securitySummary" compact />
          <div class="delivery-actions"><button type="button" @click="copyDelivery(item)"><WyIcon :d="iCopy" />复制交付信息</button><a :href="item.detailUrl" target="_blank" rel="noopener">文件详情</a><a v-if="item.previewUrl" :href="item.previewUrl" target="_blank" rel="noopener">在线预览</a><a v-if="item.downloadUrl" :href="item.downloadUrl">下载文件</a></div>
        </section>
      </div>
    </section>

    <template v-if="!uploadOnly">
    <section class="files-card" :class="{ 'has-selection': selected.length, 'is-selecting': selecting }">
      <form class="files-tools" @submit.prevent>
        <el-input v-model="filters.keyword" class="files-search" placeholder="搜索名称、编号、MD5 或类型" clearable maxlength="180" aria-label="文件搜索" enterkeyhint="search" @keyup.enter="search" @clear="search"><template #prefix><WyIcon :d="iSearch" /></template></el-input>
        <el-select v-model="filters.sort" class="files-sort" aria-label="文件排序" @change="sortChanged"><el-option label="最近上传" value="latest" /><el-option label="最近30天下载最多" value="recent_downloads" /><el-option label="最早上传" value="oldest" /><el-option label="文件从大到小" value="size_desc" /><el-option label="文件从小到大" value="size_asc" /><el-option label="最近访问最多" value="active" /><el-option label="完整下载最多" value="downloads" /><el-option v-if="management" label="队列：下一个优先" value="queue_next" /><el-option v-if="management" label="队列：最后一个优先" value="queue_last" /></el-select>
        <div v-if="!route.path.endsWith('/recycle')" class="wy-seg files-status" role="group" aria-label="检测标签"><button v-for="item in statusTabs" :key="item.value" type="button" :class="{ 'is-active': filters.status === item.value }" :aria-pressed="filters.status === item.value" :title="item.title" @click="pickStatus(item.value)">{{ item.label }}</button></div>
        <div class="tools-end">
          <span class="mobile-total">共 {{ total }} 个文件</span>
          <el-button v-if="selectionAllowed" class="mobile-only" :disabled="!files.length" @click="toggleSelecting">{{ selecting ? '完成' : '选择' }}</el-button>
          <el-button v-if="selectionAllowed && selecting" class="mobile-only" :disabled="!selectableFiles.length || batchBusy" @click="togglePageSelection">{{ pageFullySelected ? '取消全选' : '全选本页' }}</el-button>
          <div v-if="!management" class="wy-seg view-switch" role="group" aria-label="显示方式"><button type="button" :class="{ 'is-active': view === 'list' }" aria-label="列表" title="列表" @click="setView('list')"><WyIcon :d="iList" /></button><button type="button" :class="{ 'is-active': view === 'grid' }" aria-label="卡片" title="卡片" @click="setView('grid')"><WyIcon :d="iGrid" /></button></div>
          <button class="icon-btn" type="button" aria-label="刷新" title="刷新" :disabled="loading" @click="load"><WyIcon :d="iRefresh" /></button>
        </div>
      </form>

      <div v-if="selected.length" class="batch-bar" role="toolbar" aria-label="批量操作">
        <button class="icon-btn" type="button" aria-label="取消选择" title="取消选择" @click="clearSelected"><WyIcon :d="iClose" /></button>
        <strong>已选 {{ selected.length }} 项</strong>
        <div class="batch-buttons">
          <el-button v-if="canBatchAccess" :disabled="!quota || batchBusy" @click="quota && accessSettings?.open(quota, selected)">批量设置</el-button>
          <el-button v-if="canMaintainBatch" :disabled="batchBusy" @click="openMaintenance">批量维护</el-button>
          <el-dropdown v-if="canReview" trigger="click" @command="openBatchReview"><el-button :disabled="batchBusy">批量审核<el-icon class="el-icon--right"><ArrowDown /></el-icon></el-button><template #dropdown><el-dropdown-menu><el-dropdown-item command="approve">解封 / 人工通过</el-dropdown-item><el-dropdown-item command="block">封禁文件</el-dropdown-item><el-dropdown-item command="rescan">重新检测（排队）</el-dropdown-item></el-dropdown-menu></template></el-dropdown>
          <el-button v-if="canZip" :disabled="batchBusy" @click="openZip">打包下载</el-button>
          <template v-if="deleteAllowed">
            <el-button v-if="trash" :disabled="batchBusy" @click="mutate('restore', selected)">恢复</el-button>
            <el-button type="danger" plain :disabled="batchBusy" @click="mutate(trash ? 'purge' : 'trash', selected)">{{ trash ? '彻底删除' : '移入回收站' }}</el-button>
          </template>
        </div>
      </div>

      <el-alert v-if="batchFailures.length" class="notice" type="warning" :closable="true" @close="batchFailures = []" title="部分文件未处理成功" show-icon>
        <p v-for="failure in batchFailures" :key="failure.fileId" class="failure-detail">{{ failure.name }}：{{ failure.message }}</p>
      </el-alert>

      <el-table v-if="view === 'list' || management" ref="table" v-loading="loading || batchBusy" class="desktop-table" :data="files" row-key="fileId" @selection-change="selectionChanged">
        <el-table-column v-if="selectionAllowed" type="selection" width="44" :selectable="selectable" />
        <el-table-column label="文件名称" min-width="250"><template #default="{ row }"><button type="button" class="file-name" @click="openFileDetail(row)"><FileTile :name="row.name" :size="40" /><span class="file-name-copy"><strong :title="row.name">{{ row.name }}</strong><small>{{ fileNote(row) }}</small></span></button></template></el-table-column>
        <el-table-column label="大小" width="92"><template #default="{ row }"><span class="cell-muted">{{ formatFileSize(row.byteSize) }}</span></template></el-table-column>
        <el-table-column label="检测状态" :min-width="management ? 170 : 150"><template #default="{ row }"><SecuritySummary v-if="row.securitySummary" :summary="row.securitySummary" :queue-ahead="row.queueAhead ?? row.queue_ahead" :eta-seconds="row.etaSeconds ?? row.eta_seconds" :details-button="false" compact quiet /><template v-else><el-tag :type="fileStatus(row).type" size="small">{{ fileStatus(row).label }}</el-tag><span v-if="queueStatusText(row)" class="queue-inline">{{ queueStatusText(row) }}</span></template><span v-if="management && row.queueRank" class="queue-inline">当前队列第 {{ row.queueRank }} 位</span></template></el-table-column>
        <el-table-column v-if="management" label="上传者" min-width="180"><template #default="{ row }"><div class="desktop-origin"><span :title="row.uploaderUserName || ''">{{ row.userId ? row.uploaderName || row.uploaderUserName || '未命名用户' : '游客' }}<template v-if="row.userId && row.uploaderUserName && row.uploaderUserName !== row.uploaderName">（{{ row.uploaderUserName }}）</template></span><small :title="[row.uploadIp && `上传 IP ${row.uploadIp}`, row.uploadIpLocation].filter(Boolean).join(' · ')"><template v-if="row.userId">ID: {{ row.userId }} · </template>{{ row.uploadIp || '未记录 IP' }}<template v-if="row.uploadIpLocation"> · {{ row.uploadIpLocation }}</template></small></div></template></el-table-column>
        <el-table-column :label="trash ? '删除时间' : '上传时间'" width="142"><template #default="{ row }"><span class="cell-muted">{{ formatTime(trash ? row.deletedAt : row.createdAt) }}</span></template></el-table-column>
        <el-table-column label="操作" align="right" :width="trash ? 150 : 128" :fixed="management && !wideScreen ? false : 'right'"><template #default="{ row }"><div class="row-actions">
          <template v-if="trash"><template v-if="allowed('delete', row)"><el-button link type="primary" @click="mutate('restore', [row.fileId])">恢复</el-button><el-button link type="danger" @click="mutate('purge', [row.fileId])">彻底删除</el-button></template></template>
          <template v-else><button v-if="management && canReview" class="icon-btn" type="button" aria-label="详情/预览" title="详情/预览" @click="openFileDetail(row)"><WyIcon :d="iEye" /></button><button v-else-if="allowed('edit', row)" class="icon-btn" type="button" aria-label="外链设置" title="外链设置" @click="openLink(row)"><WyIcon :d="iLink" /></button><button v-if="allowed('download', row)" class="icon-btn" type="button" aria-label="下载" :title="mayDownload(row) ? '下载' : '检测通过后可下载'" :disabled="!mayDownload(row) || downloading.has(row.fileId)" @click="download(row)"><WyIcon :d="iDownload" /></button><RowMenu :items="rowItems(row)" :label="`${row.name} 的更多操作`" @select="rowCommand(row, $event)" /></template>
        </div></template></el-table-column>
        <template #empty><el-empty :description="emptyText" :image-size="75" /></template>
      </el-table>

      <div v-else v-loading="loading || batchBusy" class="file-grid">
        <el-empty v-if="!files.length" :description="emptyText" :image-size="75" />
        <article v-for="file in files" :key="file.fileId" :class="{ 'is-picked': selected.includes(file.fileId) }">
          <div class="grid-top"><el-checkbox v-if="selectionAllowed" :model-value="selected.includes(file.fileId)" :disabled="!selectable(file)" :aria-label="`选择 ${file.name}`" @change="value => toggleSelected(file.fileId, !!value)" /><RowMenu :items="menuItems(file)" :label="`${file.name} 的更多操作`" @select="rowCommand(file, $event)" /></div>
          <button type="button" class="grid-open" @click="openFileDetail(file)"><FileTile :name="file.name" :size="68" /><strong :title="file.name">{{ file.name }}</strong><small>{{ formatFileSize(file.byteSize) }} · {{ formatTime(trash ? file.deletedAt : file.createdAt).slice(0, 10) }}</small></button>
          <el-tag size="small" :type="fileStatus(file).type">{{ file.securitySummary?.displayStatus || fileStatus(file).label }}</el-tag>
        </article>
      </div>

      <div v-loading="loading || batchBusy" class="mobile-files">
        <el-empty v-if="!files.length" :description="emptyText" :image-size="70" />
        <article v-for="file in files" :key="file.fileId" class="mobile-file">
          <el-checkbox v-if="selectionAllowed && selecting" :model-value="selected.includes(file.fileId)" :disabled="!selectable(file)" :aria-label="`选择 ${file.name}`" @change="value => toggleSelected(file.fileId, !!value)" />
          <FileTile :name="file.name" :size="44" />
          <div class="mobile-main">
            <button type="button" class="mobile-name" :title="file.name" @click="openFileDetail(file)">{{ file.name }}</button>
            <p>{{ formatFileSize(file.byteSize) }} · {{ formatTime(trash ? file.deletedAt : file.createdAt) }}</p>
            <p v-if="management">{{ file.userId ? `${file.uploaderName || file.uploaderUserName || '未命名用户'} · ID: ${file.userId}` : '游客上传' }}<template v-if="file.uploadIp"> · {{ file.uploadIp }}<template v-if="file.uploadIpLocation"> {{ file.uploadIpLocation }}</template></template></p>
            <div class="mobile-status"><SecuritySummary v-if="file.securitySummary" :summary="file.securitySummary" :queue-ahead="file.queueAhead ?? file.queue_ahead" :eta-seconds="file.etaSeconds ?? file.eta_seconds" :details-button="false" compact quiet /><el-tag v-else size="small" :type="fileStatus(file).type">{{ fileStatus(file).label }}</el-tag><span v-if="!file.securitySummary && queueStatusText(file)" class="queue-inline">{{ queueStatusText(file) }}</span><span v-if="management && file.queueRank" class="queue-inline">当前队列第 {{ file.queueRank }} 位</span><span class="mobile-note">{{ fileNote(file) }}</span></div>
          </div>
          <RowMenu :items="menuItems(file)" :label="`${file.name} 的更多操作`" @select="rowCommand(file, $event)" />
        </article>
      </div>

      <div class="file-pagination"><span class="secondary">共 {{ total }} 个文件</span><el-button v-if="!management && zipIds.length && auth.hasPermi('pan:zip:list')" link type="primary" @click="zipVisible = true">打包任务</el-button><el-select v-model="pageSize" aria-label="每页文件数量" @change="search"><el-option v-for="size in [5,10,20,50,100,200]" :key="size" :label="`${size} 条/页`" :value="size" /></el-select><el-pagination v-model:current-page="page" :page-size="pageSize" :total="total" :pager-count="5" layout="prev, pager, next" background @current-change="load" /></div>
    </section>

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
import { useMediaQuery } from '@vueuse/core'
import { ElMessage, ElMessageBox, type ElTable } from 'element-plus'
import { ArrowDown } from '@element-plus/icons-vue'
import WyIcon from '@/components/WyIcon.vue'
import RowMenu, { type RowMenuItem } from '@/components/RowMenu.vue'
import { iCheck, iClose, iCopy, iDownload, iEye, iFolder, iGrid, iLink, iList, iLock, iPlus, iRefresh, iRename, iRestore, iSearch, iSettings, iTrash, iUpload } from '@/icons/line'
import FileTile from '@/components/FileTile.vue'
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
// 管理端操作列较宽：屏幕够宽时固定在右侧，窄屏随表格横向滚动。
const wideScreen = useMediaQuery('(min-width: 1200px)')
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
const headline = computed(() => fastUpload.value ? '当前通过亚太上传域名传输；上传完成后可前往主站查看文件。'
  : uploadOnly.value ? '选择文件并设置交付方式，上传进度和检测结果会集中显示在这里。'
  : management.value ? '查看并维护全站权限范围内的文件。'
  : trash.value ? '误删的文件可以恢复，彻底删除后无法找回。'
  : quota.value ? `已用 ${formatFileSize(quota.value.usedBytes)} / ${quota.value.storageBytes === 0 ? '不限' : formatFileSize(quota.value.storageBytes)}` : '')
const emptyText = computed(() => error.value ? '加载失败，请重试' : trash.value ? '回收站是空的' : filters.keyword || filters.status ? '没有找到匹配的文件' : '还没有文件，上传一个试试')
const statusTabs = computed(() => [
  { value: '', label: '全部', title: '全部状态' }, { value: 'passed', label: '已通过', title: '已通过' }, { value: 'detecting', label: '检测中', title: '检测中' },
  { value: 'queued', label: '审核中', title: '审核中（全部未结案）' }, { value: 'retry_wait', label: '检测异常', title: '检测异常' }, { value: 'blocked', label: '未通过', title: '未通过' },
  ...(management.value ? [{ value: 'trash', label: '回收站', title: '回收站' }] : []),
])
function pickStatus(value: string) { if (filters.status === value) return; filters.status = value; statusChanged() }
// 显示方式只记在本机，读写失败时按列表显示。
const savedView = () => { try { return localStorage.getItem('rustpan.files.view') === 'grid' ? 'grid' : 'list' } catch { return 'list' } }
const view = ref<'list' | 'grid'>(savedView())
function setView(value: 'list' | 'grid') { if (view.value === value) return; clearSelected(); view.value = value; try { localStorage.setItem('rustpan.files.view', value) } catch { /* 仅影响下次打开时的默认显示。 */ } }
const selecting = ref(false)
function clearSelected() { selected.value = []; table.value?.clearSelection() }
function toggleSelecting() { selecting.value = !selecting.value; if (!selecting.value) clearSelected() }
const fileNote = (file: PanFile) => [myFiles.value ? visibilityLabel(file.visibility) : '', myFiles.value && file.passwordRequired ? '需提取码' : '', file.storageProfile?.speedClass === 'high_speed' ? '高速文件' : '普通文件'].filter(Boolean).join(' · ')
/** 表格里已露出下载和主要操作，菜单只放其余项。 */
function rowItems(file: PanFile): RowMenuItem[] {
  const edit = allowed('edit', file), review = management.value && canReview.value
  return [
    ...(edit && review ? [{ key: 'link', label: '外链设置', icon: iLink }] : []),
    ...(edit ? [{ key: 'rename', label: '重命名', icon: iRename }] : []),
    ...(review ? [{ key: 'approve', label: file.securityStatus === 'blocked' ? '解封 / 人工通过' : '人工通过', icon: iCheck, divided: edit }, { key: 'rescan', label: '重新检测', icon: iRefresh }, { key: 'block', label: '封禁', icon: iLock, danger: true }] : []),
    ...(allowed('delete', file) ? [{ key: 'trash', label: '删除', icon: iTrash, danger: true, divided: edit || review }] : []),
  ]
}
/** 卡片和手机列表没有单独按钮，全部操作都在菜单里。 */
function menuItems(file: PanFile): RowMenuItem[] {
  if (trash.value) return allowed('delete', file) ? [{ key: 'restore', label: '恢复', icon: iRestore }, { key: 'purge', label: '彻底删除', icon: iTrash, danger: true, divided: true }] : []
  const rest = rowItems(file)
  return [
    ...(management.value && canReview.value ? [{ key: 'detail', label: '详情/预览', icon: iEye }] : []),
    ...(allowed('download', file) ? [{ key: 'download', label: mayDownload(file) ? '下载' : '检测通过后可下载', icon: iDownload, disabled: !mayDownload(file) || downloading.value.has(file.fileId) }] : []),
    ...(allowed('edit', file) && !rest.some(item => item.key === 'link') ? [{ key: 'link', label: '外链设置', icon: iLink }] : []),
    ...rest,
  ]
}
function rowCommand(file: PanFile, key: string) {
  if (key === 'detail') openFileDetail(file)
  else if (key === 'download') void download(file)
  else if (key === 'link') openLink(file)
  else if (key === 'rename') openRename(file)
  else if (key === 'trash' || key === 'restore' || key === 'purge') void mutate(key, [file.fileId])
  else reviewCommand(file, key)
}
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
// 首页等入口会带上文件名，直接定位到那个文件。
const queryKeyword = () => String(route.query.keyword || '').slice(0, 180)
watch(() => route.fullPath, () => { filters.keyword = queryKeyword(); filters.status = ''; filters.sort = 'latest'; selecting.value = false; page.value = 1; pageSize.value = management.value ? 5 : 10; void load() })
onMounted(async () => { document.addEventListener('paste', pasteFiles); const config = await transferConfig(); fastAvailable.value = !!config.uploadBaseUrl && config.uploadBaseUrl !== location.origin; filters.keyword = queryKeyword(); await load(); if (route.query.upload === '1') { await nextTick(); dropArea.value?.focus() } })
onBeforeUnmount(() => { document.removeEventListener('paste', pasteFiles); alive = false; loadVersion++; for (const item of queue.value) if (['uploading', 'completing'].includes(item.state)) pause(item) })
</script>

<style scoped lang="scss">
.files-page { color: var(--wy-text); }
.page-heading, .card-heading { display: flex; justify-content: space-between; align-items: center; gap: 16px; }
.heading-actions { display: flex; gap: 8px; flex-shrink: 0; }
.heading-actions .el-button { margin-left: 0; }
.secondary, .queue-hint { font-size: 13px; font-weight: 400; color: var(--wy-muted); }
.notice { margin-bottom: 14px; }
.files-card, .upload-zone, .upload-settings { border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }

/* ---- 上传 ---- */
.upload-layout { display: grid; grid-template-columns: minmax(0, 1fr) 330px; gap: var(--wy-gap); margin-bottom: var(--wy-gap); }
.upload-zone { position: relative; display: flex; min-height: 330px; flex-direction: column; align-items: center; justify-content: center; padding: 32px 24px; text-align: center; outline: none; }
.upload-zone::before { content: ''; position: absolute; inset: 14px; border: 1.5px dashed var(--wy-border); border-radius: 12px; pointer-events: none; transition: border-color .15s; }
.upload-zone:is(:hover, :focus-visible)::before { border-color: var(--el-color-primary); }
.upload-zone .kind-tile { --tile: 60px; margin-bottom: 16px; }
.upload-zone strong { font-size: 17px; font-weight: 600; }
.upload-zone p { margin: 6px 0 0; color: var(--wy-muted); font-size: 13.5px; line-height: 1.6; }
.upload-buttons { position: relative; display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 20px; }
.upload-buttons .el-button { margin-left: 0; }
.upload-settings { display: flex; flex-direction: column; gap: 14px; padding: 18px 20px 20px; }
.upload-settings h2, .card-heading h2 { margin: 0; }
.setting-field { display: grid; gap: 6px; }
.setting-field > span { color: var(--wy-muted); font-size: 13px; }
.setting-field > b { font-size: 13.5px; font-weight: 500; line-height: 1.6; }
.setting-field .el-checkbox { height: 24px; }
.setting-note { margin: 0; color: var(--wy-muted); font-size: 12.5px; line-height: 1.65; }
.quota-block { display: grid; gap: 8px; margin-top: auto; padding-top: 14px; border-top: 1px solid var(--wy-line); font-size: 13px; }
.quota-block > div:first-child { display: flex; justify-content: space-between; gap: 10px; }
.quota-block b { font-weight: 600; }
.quota-block p { margin: 0; color: var(--wy-muted); font-size: 12.5px; line-height: 1.5; }
.hidden-input { display: none; }
.upload-card { margin-bottom: var(--wy-gap); padding-bottom: 6px !important; }
.queue-hint { margin: 2px 0 4px; line-height: 1.6; }
.upload-task { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 4px 14px; padding: 14px 0; border-top: 1px solid var(--wy-line); }
.task-main { min-width: 0; }
.task-title { display: flex; justify-content: space-between; gap: 12px; line-height: 22px; }
.task-title strong { overflow: hidden; font-size: 14px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.task-title span { flex-shrink: 0; color: var(--wy-regular); font-size: 13px; font-variant-numeric: tabular-nums; }
.task-main .el-progress { margin: 5px 0 3px; }
.task-transfer, .task-message { margin: 2px 0 0; color: var(--wy-muted); font-size: 12.5px; line-height: 1.6; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.task-message.failure { color: var(--wy-danger-ink); }
.task-actions { display: flex; gap: 12px; }
.task-actions .el-button { margin-left: 0; }
.delivery-result { display: grid; grid-column: 2 / -1; gap: 10px; margin-top: 8px; padding: 12px 14px; border-radius: 12px; background: var(--wy-soft); font-size: 13px; }
.delivery-heading { display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--wy-muted); }
.delivery-heading .el-checkbox { height: 24px; }
.delivery-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.delivery-actions a, .delivery-actions button { display: inline-flex; align-items: center; justify-content: center; gap: 6px; height: 32px; padding: 0 12px; border: 1px solid var(--wy-border); border-radius: 9px; background: var(--wy-surface); color: var(--wy-text); font: inherit; font-weight: 500; text-decoration: none; cursor: pointer; }
.delivery-actions a:hover, .delivery-actions button:hover { background: var(--wy-soft-strong); }
.delivery-actions .wy-icon { font-size: 16px; }

/* ---- 文件列表：筛选、批量操作、列表、分页同在一张卡 ---- */
.files-card { padding: 14px 16px; }
.upload-card.files-card { padding: 16px 20px; }
.files-tools, .batch-bar { display: flex; align-items: center; gap: 10px; min-height: 38px; margin-bottom: 12px; }
.files-search { flex: 1 1 200px; max-width: 300px; }
.files-search .wy-icon { font-size: 18px; }
.files-sort { flex: 0 0 158px; }
.tools-end { display: flex; align-items: center; gap: 6px; margin-left: auto; }
.tools-end .el-button { margin: 0; }
.view-switch > button { min-width: 34px; padding: 0 8px; }
.mobile-only, .mobile-total { display: none; }
.batch-bar { padding: 0 6px; border-radius: 11px; background: var(--wy-soft); }
.batch-bar > strong { font-size: 13.5px; font-weight: 600; white-space: nowrap; }
.batch-buttons { display: flex; align-items: center; gap: 6px; margin-left: auto; }
.batch-buttons :deep(.el-button) { height: 30px !important; margin-left: 0; padding: 5px 12px !important; border-radius: 8px; font-size: 13px; }
.file-name { display: flex; align-items: center; gap: 12px; width: 100%; min-width: 0; padding: 0; border: 0; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; }
.file-name:focus-visible, .mobile-name:focus-visible, .grid-open:focus-visible { border-radius: 8px; outline: 2px solid var(--el-color-primary); outline-offset: 2px; }
.file-name-copy { display: grid; min-width: 0; line-height: 20px; }
.file-name-copy strong { overflow: hidden; font-size: 14px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.file-name:hover strong, .mobile-name:hover { color: var(--wy-accent-ink); }
.file-name-copy small { overflow: hidden; color: var(--wy-muted); font-size: 12px; text-overflow: ellipsis; white-space: nowrap; }
.cell-muted { color: var(--wy-muted); font-size: 13px; white-space: nowrap; }
.row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 2px; }
.row-actions .el-button { margin: 0 0 0 10px; }
.queue-inline { margin-left: 8px; color: var(--wy-muted); font-size: 12px; line-height: 1.35; }
.desktop-origin { display: grid; min-width: 0; font-size: 13.5px; line-height: 20px; }
.desktop-origin > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.desktop-origin small { color: var(--wy-muted); font-size: 12px; line-height: 17px; }
.files-page :deep(.desktop-table .el-table__cell) { padding: 9px 0; }
.files-page :deep(.desktop-table .el-table__header .el-table__cell) { padding: 0; }
.failure-detail { margin: 5px 0; overflow-wrap: anywhere; }
.file-pagination { display: flex; align-items: center; gap: 12px; margin-top: 12px; padding: 0 4px; }
.file-pagination > .secondary { margin-right: auto; }
.file-pagination .el-select { width: 108px; flex-shrink: 0; }
.file-pagination :deep(.el-select__wrapper) { min-height: 32px; }

/* 卡片视图 */
.file-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(178px, 1fr)); gap: 12px; min-height: 180px; }
.file-grid > .el-empty { grid-column: 1 / -1; }
.file-grid article { position: relative; display: flex; min-width: 0; flex-direction: column; align-items: center; padding: 8px 10px 14px; border: 1px solid var(--wy-line); border-radius: 14px; transition: background .15s, border-color .15s; }
.file-grid article:hover { background: var(--wy-soft); }
.file-grid article.is-picked { border-color: var(--el-color-primary); background: var(--wy-accent-soft); }
.grid-top { display: flex; align-items: center; justify-content: space-between; width: 100%; height: 34px; }
.grid-top > :last-child { margin-left: auto; }
.grid-top .el-checkbox { padding-left: 4px; }
.grid-open { display: flex; width: 100%; min-width: 0; flex-direction: column; align-items: center; padding: 0; border: 0; background: transparent; color: inherit; font: inherit; text-align: center; cursor: pointer; }
.grid-open strong { display: -webkit-box; width: 100%; height: 40px; margin: 12px 0 2px; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; font-size: 13.5px; font-weight: 600; line-height: 20px; overflow-wrap: anywhere; }
.grid-open small { margin-bottom: 10px; color: var(--wy-muted); font-size: 12px; line-height: 18px; }
.mobile-files { display: none; }

@media (max-width: 1380px) {
  .files-tools { flex-wrap: wrap; }
  .files-status { order: 3; }
  .files-search { max-width: none; }
  .tools-end { order: 2; }
  .files-status + .tools-end { margin-left: 0; }
}
@media (max-width: 1100px) { .upload-layout { grid-template-columns: minmax(0, 1fr); } .upload-zone { min-height: 270px; } }
@media (min-width: 768px) { .has-selection > .files-tools { display: none; } }
@media (max-width: 767px) {
  .wide-text { display: none; }
  .upload-zone { min-height: 0; padding: 38px 24px 34px; }
  .upload-zone::before { inset: 10px; border-radius: 10px; }
  .upload-zone strong { font-size: 16px; }
  .files-card, .upload-zone, .upload-settings { border-radius: 16px; }
  .files-card { padding: 12px 14px 14px; }
  .upload-card.files-card { padding: 14px; }
  .files-tools { gap: 8px; margin-bottom: 4px; }
  .files-search { flex: 1 1 0; min-width: 0; }
  .files-sort { flex: 0 0 116px; }
  .files-status { width: 100%; }
  .tools-end { order: 4; width: 100%; }
  .mobile-total { display: block; margin-right: auto; color: var(--wy-muted); font-size: 13px; }
  .file-pagination > .secondary { display: none; }
  .view-switch { display: none; }
  .mobile-only { display: inline-flex; height: 32px !important; padding: 5px 12px !important; }
  .desktop-table, .file-grid { display: none; }
  .mobile-files { display: block; min-height: 120px; }
  .mobile-file { display: flex; align-items: flex-start; gap: 12px; padding: 13px 0; border-bottom: 1px solid var(--wy-line); }
  .mobile-file:last-child { border-bottom: 0; }
  .mobile-file > .el-checkbox { height: 44px; margin: 0; }
  .mobile-file > :deep(.el-dropdown) { margin: 5px -8px 0 -4px; }
  .mobile-main { flex: 1; min-width: 0; }
  .mobile-name { display: -webkit-box; width: 100%; padding: 0; overflow: hidden; border: 0; background: transparent; color: inherit; font: inherit; font-size: 14px; font-weight: 600; line-height: 21px; text-align: left; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow-wrap: anywhere; cursor: pointer; }
  .mobile-main > p { margin: 1px 0 0; color: var(--wy-muted); font-size: 12.5px; line-height: 19px; overflow-wrap: anywhere; }
  .mobile-status { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; margin-top: 7px; }
  .mobile-status .queue-inline { margin: 0; }
  .mobile-note { color: var(--wy-muted); font-size: 12px; }
  .batch-bar { position: fixed; z-index: 91; right: 10px; bottom: calc(var(--wy-tabbar, 0px) + env(safe-area-inset-bottom) + 10px); left: 10px; margin: 0; padding: 8px 10px 8px 6px; border-radius: 14px; background: var(--wy-surface); box-shadow: var(--wy-shadow-pop); }
  .batch-buttons { overflow-x: auto; scrollbar-width: none; }
  .has-selection { margin-bottom: 64px; }
  .file-pagination { flex-wrap: wrap; justify-content: space-between; gap: 8px; padding: 10px 0 0; border-top: 1px solid var(--wy-line); margin-top: 0; }
  .file-pagination :deep(.el-pagination) { width: 100%; justify-content: center; }
  .upload-task { grid-template-columns: auto minmax(0, 1fr); }
  .task-actions { grid-column: 2; }
  .card-heading { flex-wrap: wrap; gap: 4px 12px; }
}
</style>
