<template>
  <div class="app-container storage-management">
    <header class="page-heading"><div><h1>存储与迁移</h1><p>管理文件存储空间，检查连接并追踪迁移与回收结果。</p></div><button class="icon-btn" type="button" aria-label="刷新数据" title="刷新数据" :disabled="loading" @click="refresh"><WyIcon :d="iRefresh" /></button></header>
    <el-alert v-if="error" :title="error" type="error" :closable="false" class="notice" />
    <el-tabs v-model="tab" @tab-change="tabChanged">
      <el-tab-pane label="存储池" name="pools">
        <div class="panel-tools"><p>免费池与付费池独立计量。回收站中的文件仍占用物理空间。</p><el-button v-if="canEdit" type="primary" @click="editPool()">新增远端池</el-button></div>
        <div v-loading="loading" class="pool-grid">
          <article v-for="item in pools" :key="item.poolKey" class="pool-card">
            <div class="card-heading"><span class="kind-tile"><WyIcon :d="item.driver === 'local' ? iStorage : iCloud" /></span><div><h3>{{ item.name }}</h3><span class="muted">{{ item.driver === 'local' ? '本地存储' : item.driver === 'quark' ? '夸克网盘' : 'R2 / S3' }} · {{ item.paidOnly ? '付费池' : '免费池' }}</span></div><el-tag size="small" :type="item.readOnly ? 'warning' : item.enabled ? 'success' : 'info'">{{ item.readOnly ? '只读保护' : item.enabled ? '启用' : '停用写入' }}</el-tag></div>
            <div class="capacity"><strong>{{ bytes(Number(item.physicalBytes || 0)) }}</strong><span>/ {{ Number(item.capacityBytes) ? bytes(Number(item.capacityBytes)) : '不限制容量' }}</span></div>
            <el-progress :percentage="Number(item.capacityBytes) ? percentage(item) : 0" :status="percentage(item) >= 90 ? 'warning' : undefined" :show-text="false" :stroke-width="5" />
            <div class="pool-facts"><span><b>{{ item.objectCount || 0 }}</b> 个对象</span><span><b>{{ item.referenceCount || 0 }}</b> 个文件引用</span></div>
            <p class="form-note">{{ item.poolKey === 'free_local' ? '默认保存在服务器的数据目录中，升级时请一并备份。' : item.readOnly ? '历史只读来源，保留已有文件引用。' : item.poolKey === 'quark_free' ? '保存访客和普通用户上传的文件。' : item.fallbackPool ? '远端暂不可用时使用已配置的本地备用池。' : item.paidOnly ? '保存会员文件，按用户套餐计算个人额度。' : '保存普通文件。' }}</p>
            <div class="card-actions"><el-button size="small" :loading="checking === item.poolKey" @click="checkHealth(item)">检查连接</el-button><el-button v-if="canEdit" size="small" @click="editPool(item)">配置</el-button><RowMenu :items="poolItems" :label="`${item.name} 的更多操作`" @select="key => key === 'files' ? showFiles(item.poolKey) : showObjects(item.poolKey)" /></div>
          </article>
        </div>
        <el-empty v-if="!pools.length && !loading && !error" description="暂无存储池" />
      </el-tab-pane>
      <el-tab-pane label="存储文件迁移" name="files" class="list-card">
        <div class="panel-tools file-filters"><el-select v-model="filePool" clearable placeholder="全部存储池" aria-label="文件所在存储池" @change="resetFiles"><el-option v-for="p in pools" :key="p.poolKey" :label="p.name" :value="p.poolKey" /></el-select><el-input v-model="fileQuery" clearable placeholder="文件名或完整文件 ID" aria-label="文件名或文件 ID" @keyup.enter="resetFiles" /><el-input-number v-model="fileUserId" :min="0" :precision="0" placeholder="用户 ID，0 为全部" aria-label="用户 ID" /><el-button @click="resetFiles">筛选</el-button><el-checkbox v-model="includeDeleted" @change="resetFiles">包含回收站</el-checkbox></div>
        <div class="panel-tools"><p>每行是一个文件。迁移按对象执行：若多个文件共用同一对象，会一起迁移，提交前请查看引用数。</p><el-button v-if="canMigrate" type="primary" :disabled="!selectedFiles.length" @click="openFileMigration">迁移所选文件所在对象（{{ selectedFileObjectCount }}）</el-button></div>
        <el-table v-loading="filesLoading" :data="files" row-key="fileId" @selection-change="selectFiles"><el-table-column v-if="canMigrate" type="selection" width="45" :selectable="fileSelectable" /><el-table-column prop="name" label="文件名" min-width="180" show-overflow-tooltip /><el-table-column label="存储池" min-width="120"><template #default="{ row }">{{ poolName(row.storagePool) }}</template></el-table-column><el-table-column prop="userId" label="用户 ID" width="100" /><el-table-column label="大小" width="105"><template #default="{ row }">{{ bytes(Number(row.byteSize)) }}</template></el-table-column><el-table-column prop="refCount" label="共享引用" width="90" /><el-table-column label="状态" width="105"><template #default="{ row }">{{ row.deletedAt ? '回收站' : objectState(row.storageState) }}</template></el-table-column><el-table-column prop="fileId" label="文件 ID" min-width="180" show-overflow-tooltip /></el-table>
        <el-empty v-if="!files.length && !filesLoading" description="没有匹配文件" />
        <div v-if="fileTotal" class="pagination"><el-pagination v-model:current-page="filePage" :page-size="10" :total="fileTotal" layout="total, prev, pager, next" :pager-count="5" @current-change="loadFiles" /></div>
      </el-tab-pane>
      <el-tab-pane label="存储对象" name="objects" class="list-card">
        <div class="panel-tools"><el-select v-model="objectPool" clearable placeholder="全部存储池" aria-label="按存储池筛选" @change="resetObjects"><el-option v-for="p in pools" :key="p.poolKey" :label="p.name" :value="p.poolKey" /></el-select><div><el-button @click="loadObjects">刷新对象</el-button><el-button v-if="canMigrate" type="primary" :disabled="!selected.length" @click="openMigration">迁移所选 {{ selected.length || '' }}</el-button></div></div>
        <el-table v-loading="objectsLoading" :data="objects" row-key="objectId" @selection-change="selectObjects">
          <el-table-column v-if="canMigrate" type="selection" width="45" :selectable="selectable" /><el-table-column prop="objectId" label="对象" width="90" /><el-table-column label="存储池" min-width="130"><template #default="{ row }">{{ poolName(row.storagePool) }}</template></el-table-column><el-table-column label="大小" width="115"><template #default="{ row }">{{ bytes(Number(row.byteSize)) }}</template></el-table-column><el-table-column prop="refCount" label="引用" width="75" /><el-table-column label="状态" width="110"><template #default="{ row }"><el-tag :type="row.readOnly ? 'warning' : row.storageState === 'ready' ? 'success' : 'info'">{{ row.readOnly ? '只读' : objectState(row.storageState) }}</el-tag></template></el-table-column><el-table-column prop="sha256" label="SHA256" min-width="180" show-overflow-tooltip /><el-table-column prop="verifiedAt" label="最近完整校验" min-width="170" />
        </el-table>
        <div v-if="objectTotal" class="pagination"><el-pagination v-model:current-page="objectPage" :page-size="10" :total="objectTotal" layout="total, prev, pager, next" :pager-count="5" @current-change="loadObjects" /></div>
      </el-tab-pane>
      <el-tab-pane label="迁移队列" name="migrations">
        <div class="panel-tools"><p>R2 到夸克迁移采用两次流式读取与完整校验，不写入本机缓存；源文件会在安全回收期后再清理。</p><div><el-button v-if="canMigrate" type="primary" :loading="campaignStarting" @click="startCampaign">迁移非当前付费用户的 R2 文件</el-button><el-button :loading="jobsLoading" @click="loadJobs">刷新队列</el-button></div></div>
        <div v-loading="jobsLoading" class="record-list"><article v-for="job in jobs" :key="job.migrationId" class="record"><div class="record-title"><strong>#{{ job.migrationId }} · 对象 {{ job.objectId }}</strong><el-tag :type="job.status === 'completed' ? 'success' : job.status === 'failed' ? 'danger' : 'info'">{{ jobState(job.status) }}</el-tag></div><p>来源：{{ job.sourcePool ? poolName(job.sourcePool) : '待识别' }} → {{ poolName(job.targetPool) }} · {{ bytes(Number(job.transferBytes || 0)) }} / {{ bytes(Number(job.sourceBytes || 0)) }} · {{ job.transferPhase || 'pending' }} · 尝试 {{ job.attempts }} 次</p><p v-if="job.status === 'completed'">已切换 {{ job.movedReferences }} 个引用，目标摘要已完整核验。</p><p v-if="job.lastError" class="error-text">{{ job.lastError }}</p><div class="record-footer"><span>{{ job.createdAt }}</span><el-button v-if="job.status === 'failed' && canMigrate" type="primary" link :loading="retrying === job.migrationId" @click="retry(job)">重新迁移</el-button></div></article><el-empty v-if="!jobs.length && !jobsLoading" description="暂无迁移任务" /></div>
        <div v-if="jobTotal" class="pagination"><el-pagination v-model:current-page="jobPage" :page-size="10" :total="jobTotal" layout="total, prev, pager, next" :pager-count="5" @current-change="loadJobs" /></div>
      </el-tab-pane>
      <el-tab-pane label="回收记录" name="logs">
        <div class="panel-tools"><p>查看系统清理与迁移审计；用户回收站引用和只读对象受保护。</p><div><el-button @click="loadLogs">刷新记录</el-button><el-button v-if="canEdit" :loading="collecting" @click="collect">回收无引用对象</el-button></div></div>
        <el-alert v-if="gcResult" :title="gcResult" type="success" :closable="false" class="notice" />
        <div v-loading="logsLoading" class="record-list"><article v-for="log in logs" :key="log.cleanupId" class="record"><div class="record-title"><strong>{{ logAction(log.action) }}</strong><span>{{ bytes(Number(log.byteSize)) }}</span></div><p>{{ poolName(log.poolKey) }} · 对象 {{ log.objectId || '—' }}<span v-if="log.fileId"> · 文件 {{ log.fileId }}</span></p><p class="muted">{{ log.createdAt }}</p></article><el-empty v-if="!logs.length && !logsLoading" description="暂无回收记录" /></div>
        <div v-if="logTotal" class="pagination"><el-pagination v-model:current-page="logPage" :page-size="10" :total="logTotal" layout="total, prev, pager, next" :pager-count="5" @current-change="loadLogs" /></div>
      </el-tab-pane>
      <el-tab-pane v-if="canIntegrations" label="远端连接" name="connections">
        <div class="panel-tools"><p>访问密钥加密保存。已有实例的地址固定，换位置需新增连接并迁移。</p><div><el-button @click="editQuark()">新增夸克连接</el-button><el-button type="primary" @click="editInstance()">新增 R2 / S3 连接</el-button></div></div>
        <div v-loading="instancesLoading" class="record-list"><article v-for="item in instances" :key="item.legacyId" class="record"><div class="record-title"><strong>连接 {{ item.legacyId }} · {{ item.bucket }}</strong><el-tag :type="item.enabled ? 'success' : 'info'">{{ item.readOnly || item.publicExposure ? '只读来源' : item.enabled ? '启用' : '停用' }}</el-tag></div><p>{{ item.endpoint }}</p><p class="muted">对象前缀：{{ item.objectPrefix }}</p><el-button type="primary" link @click="editInstance(item)">编辑连接与密钥</el-button></article><el-empty v-if="!instances.length && !instancesLoading" description="先添加R2或S3连接，再创建对应存储池" /></div>
        <div v-if="quarkInstances.length" class="record-list"><article v-for="item in quarkInstances" :key="item.legacyId" class="record"><div class="record-title"><strong>夸克连接 {{ item.legacyId }}</strong><el-tag :type="item.enabled ? 'success' : 'info'">{{ item.readOnly ? '只读' : item.enabled ? '启用' : '停用' }}</el-tag></div><p>{{ item.endpoint }}</p><p class="muted">对象前缀：{{ item.objectPrefix }}</p><el-button type="primary" link @click="editQuark(item)">编辑连接与密码</el-button></article></div>
      </el-tab-pane>
      <el-tab-pane v-if="canEdit" label="临时存储授权" name="assignments">
        <el-alert title="用于人工授予指定用户的临时存储池访问；到期后新上传使用免费池，原文件位置保持。" type="info" :closable="false" class="notice" />
        <el-form class="assignment-form" label-position="top"><el-form-item label="用户 ID"><el-input-number v-model="assignment.userId" :min="1" :precision="0" /></el-form-item><el-form-item label="存储池"><el-select v-model="assignment.poolKey"><el-option v-for="p in writablePools" :key="p.poolKey" :label="p.name" :value="p.poolKey" /></el-select></el-form-item><el-form-item label="有效天数"><el-input-number v-model="assignment.days" :min="1" :max="365" :precision="0" /></el-form-item><el-button type="primary" :loading="assigning" @click="assign">保存授权</el-button></el-form>
        <div class="record-list"><article v-for="row in assignments" :key="row.userId" class="record"><strong>用户 {{ row.userId }} · {{ poolName(row.poolKey) }}</strong><p>到期时间：{{ row.expiresAt }}</p></article><el-empty v-if="!assignments.length" description="暂无临时授权" /></div>
      </el-tab-pane>
    </el-tabs>
    <el-dialog v-model="poolDialog" :title="existingPool ? '配置存储池' : '新增远端存储池'" width="650px" class="storage-dialog" :close-on-click-modal="false">
      <el-form label-position="top"><div class="form-grid"><el-form-item label="名称"><el-input v-model="poolForm.name" maxlength="80" /></el-form-item><el-form-item label="池标识"><el-input v-model="poolForm.poolKey" :disabled="existingPool" placeholder="小写字母、数字、下划线" maxlength="32" /></el-form-item></div><el-form-item v-if="!existingPool" label="存储方式"><el-select v-model="poolForm.driver" @change="poolForm.configRef = null; poolForm.fallbackPool = null"><el-option label="R2 / S3" value="s3" /><el-option label="夸克网盘（WebDAV）" value="quark" /></el-select></el-form-item><el-form-item v-if="poolForm.driver === 's3'" label="远端连接"><el-select v-model="poolForm.configRef" :disabled="existingPool && Number(poolForm.objectCount || 0) > 0" placeholder="选择连接"><el-option v-for="item in instances" :key="item.legacyId" :label="`${item.legacyId} · ${item.bucket}${item.readOnly || item.publicExposure ? '（只读来源）' : ''}`" :disabled="!!(item.readOnly || item.publicExposure) && !poolForm.readOnly" :value="item.legacyId" /><el-option v-if="poolForm.configRef && !instances.some(x => x.legacyId === poolForm.configRef)" :label="`连接 ${poolForm.configRef}`" :value="poolForm.configRef" /></el-select></el-form-item><el-form-item v-if="poolForm.driver === 'quark'" label="夸克 WebDAV 连接"><el-select v-model="poolForm.configRef" :disabled="existingPool && Number(poolForm.objectCount || 0) > 0" placeholder="选择连接"><el-option v-for="item in quarkInstances" :key="item.legacyId" :label="`夸克连接 ${item.legacyId}`" :disabled="!!item.readOnly && !poolForm.readOnly" :value="item.legacyId" /></el-select></el-form-item><el-form-item label="容量上限（GiB，0为不限）"><el-input-number v-model="capacityGiB" :min="0" :max="1048576" :precision="3" /></el-form-item><div class="switches"><el-form-item label="接收新文件"><el-switch v-model="poolForm.enabled" /></el-form-item><el-form-item label="只读保护"><el-switch v-model="poolForm.readOnly" :disabled="originalReadOnly" /></el-form-item></div><el-form-item v-if="poolForm.driver === 's3' || poolForm.driver === 'quark'" label="远端故障时的本地兜底"><el-select v-model="poolForm.fallbackPool" clearable placeholder="不启用兜底"><el-option label="付费本地池" value="paid_local" /></el-select></el-form-item><template v-if="poolForm.driver === 's3'"><el-divider content-position="left">公共长期下载</el-divider><el-form-item label="储存桶直连域名"><el-input v-model="poolForm.publicBaseUrl" placeholder="https://download.example.com" /></el-form-item><el-form-item label="自动迁移阈值（完整下载次数，0为关闭）"><el-input-number v-model="poolForm.archiveDownloads" :min="0" :max="1000000" :precision="0" /></el-form-item><p class="form-note">只迁移已审核、公开、免费且无提取码的免费池对象；不符合条件的对象仍经本站鉴权，策略改变后会自动迁回本地池。</p></template></el-form>
      <template #footer><el-button @click="poolDialog = false">取消</el-button><el-button type="primary" :loading="savingPool" @click="savePoolForm">保存配置</el-button></template>
    </el-dialog>
    <el-dialog v-model="quarkDialog" :title="existingQuark ? '编辑夸克连接' : '新增夸克连接'" width="620px" class="storage-dialog" :close-on-click-modal="false">
      <el-form label-position="top"><el-form-item label="连接编号"><el-input-number v-model="quarkForm.legacyId" :disabled="existingQuark" :min="1" :precision="0" /></el-form-item><el-form-item label="WebDAV 地址"><el-input v-model="quarkForm.endpoint" :disabled="existingQuark" placeholder="http://127.0.0.1:17883/ 或 https://dav.example.com/" /></el-form-item><el-form-item label="独立对象前缀"><el-input v-model="quarkForm.objectPrefix" :disabled="existingQuark" placeholder="rustpan/v1/" /></el-form-item><div class="form-grid"><el-form-item label="WebDAV 用户名"><el-input v-model="quarkForm.username" autocomplete="off" /></el-form-item><el-form-item label="WebDAV 密码"><el-input v-model="quarkForm.password" type="password" show-password autocomplete="new-password" /></el-form-item></div><div class="switches"><el-form-item label="启用连接"><el-switch v-model="quarkForm.enabled" /></el-form-item><el-form-item label="只读"><el-switch v-model="quarkForm.readOnly" /></el-form-item></div><p class="form-note">使用 quarkdrive-webdav 或 OpenList 提供的私有 WebDAV 地址；仅本机 127.0.0.1 可用 HTTP，其他地址必须 HTTPS。夸克 Cookie 只配置在网关；此处密码加密保存，星号表示保留原密码。</p></el-form>
      <template #footer><el-button @click="quarkDialog = false">取消</el-button><el-button type="primary" :loading="savingQuark" @click="saveQuark">保存连接</el-button></template>
    </el-dialog>
    <el-dialog v-model="instanceDialog" :title="existingInstance ? '编辑远端连接' : '新增远端连接'" width="680px" class="storage-dialog" :close-on-click-modal="false">
      <el-form label-position="top"><div class="form-grid"><el-form-item label="连接编号"><el-input-number v-model="instanceForm.legacyId" :disabled="existingInstance" :min="1" :precision="0" /></el-form-item><el-form-item label="区域"><el-input v-model="instanceForm.region" :disabled="existingInstance" placeholder="R2使用 auto" /></el-form-item></div><el-form-item label="HTTPS 端点"><el-input v-model="instanceForm.endpoint" :disabled="existingInstance" placeholder="https://…r2.cloudflarestorage.com" /></el-form-item><el-form-item label="存储桶"><el-input v-model="instanceForm.bucket" :disabled="existingInstance" /></el-form-item><el-form-item label="新对象前缀"><el-input v-model="instanceForm.objectPrefix" :disabled="existingInstance" placeholder="rustpan/v1/" /></el-form-item><el-form-item label="Access Key ID"><el-input v-model="instanceForm.accessKeyId" type="password" show-password autocomplete="off" /></el-form-item><el-form-item label="Secret Access Key"><el-input v-model="instanceForm.secretAccessKey" type="password" show-password autocomplete="new-password" /></el-form-item><el-form-item label="启用连接"><el-switch v-model="instanceForm.enabled" /></el-form-item><p class="form-note">星号保留已有密钥。保存连接不会创建存储桶或测试对象。</p></el-form>
      <template #footer><el-button @click="instanceDialog = false">取消</el-button><el-button type="primary" :loading="savingInstance" @click="saveInstance">保存连接</el-button></template>
    </el-dialog>
    <el-dialog v-model="migrationDialog" title="迁移所选对象" width="640px" class="storage-dialog" :close-on-click-modal="false">
      <p>已选择 {{ migrationSelection.length }} 个对象。共享文件及回收站引用会随对象一起迁移。</p><el-form label-position="top"><el-form-item label="目标池"><el-select v-model="targetPool" :disabled="preflighting || queueing" placeholder="选择目标存储池" @change="preflight = []"><el-option v-for="p in writablePools" :key="p.poolKey" :label="p.name" :value="p.poolKey" /></el-select></el-form-item></el-form><el-button :disabled="!targetPool" :loading="preflighting" @click="checkMigration">检查所选对象</el-button><div v-if="preflight.length" class="preflight"><p v-for="item in preflight" :key="item.objectId"><el-tag :type="item.allowed ? 'success' : 'warning'">{{ item.allowed ? '可迁移' : '暂不可迁移' }}</el-tag> 对象 {{ item.objectId }} · {{ item.referenceCount ?? '?' }} 个文件引用 <span v-if="item.error"> · {{ item.error }}</span></p></div><el-alert v-if="migrationResult" :title="migrationResult" type="info" :closable="false" class="notice" />
      <template #footer><el-button @click="migrationDialog = false">关闭</el-button><el-button type="primary" :loading="queueing" :disabled="preflighting || !preflight.some(x => x.allowed)" @click="queueMigration">提交可迁移对象</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import WyIcon from '@/components/WyIcon.vue'
import RowMenu, { type RowMenuItem } from '@/components/RowMenu.vue'
import { iBox, iCloud, iFiles, iRefresh, iStorage } from '@/icons/line'
const poolItems: RowMenuItem[] = [{ key: 'files', label: '筛选文件', icon: iFiles }, { key: 'objects', label: '查看对象', icon: iBox }]
import { ElMessage, ElMessageBox } from 'element-plus'
import auth from '@/plugins/auth'
import useUserStore from '@/store/modules/user'
import { startInactivePaidR2Campaign, storagePools, savePool, storageHealth, storageObjects, storageFiles, storageMigrations, migrateObjects, migrationPreflight, retryMigration, storageLogs, storageGc, storageInstances, saveStorageInstances, storageAssignments, saveStorageAssignment, type StoragePool, type StorageObject, type StorageFile, type StorageMigration, type CleanupLog, type StorageInstance, type QuarkInstance, type Assignment } from '@/api/pan-storage'
const user = useUserStore(), canEdit = computed(() => Number(user.id) === 1 && auth.hasPermi('pan:storage:edit')), canMigrate = computed(() => auth.hasPermi('pan:storage:migrate')), canIntegrations = computed(() => Number(user.id) === 1 && auth.hasPermi('pan:integration:config:edit'))
const tab = ref('pools'), loading = ref(false), error = ref(''), pools = ref<StoragePool[]>([]), checking = ref('')
const writablePools = computed(() => pools.value.filter(p => p.enabled && !p.readOnly))
const objects = ref<StorageObject[]>([]), objectsLoading = ref(false), objectPool = ref(''), objectPage = ref(1), objectTotal = ref(0), selected = ref<StorageObject[]>([])
const files = ref<StorageFile[]>([]), filesLoading = ref(false), filePool = ref(''), fileQuery = ref(''), fileUserId = ref(0), includeDeleted = ref(false), filePage = ref(1), fileTotal = ref(0), selectedFiles = ref<StorageFile[]>([])
const selectedFileObjectCount = computed(() => new Set(selectedFiles.value.map(row => row.objectId)).size)
const jobs = ref<StorageMigration[]>([]), jobsLoading = ref(false), jobPage = ref(1), jobTotal = ref(0), retrying = ref(0), campaignStarting = ref(false)
const logs = ref<CleanupLog[]>([]), logsLoading = ref(false), logPage = ref(1), logTotal = ref(0), collecting = ref(false), gcResult = ref('')
const instances = ref<StorageInstance[]>([]), instancesLoading = ref(false), assignments = ref<Assignment[]>([]), assigning = ref(false), assignment = reactive({ userId: 1, poolKey: 'paid_local', days: 30 })
const quarkInstances = ref<QuarkInstance[]>([]), quarkDialog = ref(false), existingQuark = ref(false), savingQuark = ref(false)
const quarkDefaults = (): QuarkInstance => ({ legacyId: 1, enabled: true, endpoint: '', username: '', password: '', objectPrefix: 'rustpan/v1/', readOnly: false })
const quarkForm = reactive<QuarkInstance>(quarkDefaults())
const poolDialog = ref(false), existingPool = ref(false), originalReadOnly = ref(false), savingPool = ref(false), capacityGiB = ref(0)
const poolDefaults = (): StoragePool => ({ poolKey: '', driver: 's3', name: '', enabled: true, readOnly: false, configRef: null, capacityBytes: 0, cleanupEnabled: false, targetPercent: 90, cleanupBatch: 300, idleDays: 30, fallbackPool: null, publicBaseUrl: '', archiveDownloads: 0 })
const poolForm = reactive<StoragePool>(poolDefaults()), instanceDialog = ref(false), existingInstance = ref(false), savingInstance = ref(false)
const instanceDefaults = (): StorageInstance => ({ legacyId: 1, enabled: true, endpoint: '', region: 'auto', bucket: '', accessKeyId: '', secretAccessKey: '', objectPrefix: 'rustpan/v1/', publicUrl: '' })
const instanceForm = reactive<StorageInstance>(instanceDefaults()), migrationDialog = ref(false), migrationSelection = ref<StorageObject[]>([]), targetPool = ref(''), preflighting = ref(false), queueing = ref(false), migrationResult = ref(''), preflight = ref<{ objectId: number; allowed: boolean; referenceCount?: number; error?: string }[]>([])
const message = (e: unknown) => e instanceof Error ? e.message : '操作失败，请稍后重试'
const bytes = (n: number) => n < 1024 ? `${n} B` : n < 1024 ** 2 ? `${(n / 1024).toFixed(1)} KiB` : n < 1024 ** 3 ? `${(n / 1024 ** 2).toFixed(1)} MiB` : `${(n / 1024 ** 3).toFixed(2)} GiB`
const percentage = (p: StoragePool) => Math.min(100, Math.round(Number(p.physicalBytes || 0) / Number(p.capacityBytes) * 100))
const poolName = (key: string) => pools.value.find(p => p.poolKey === key)?.name || key
const objectLabels: Record<string, string> = { ready: '可用', writing: '写入中', deleting: '回收中' }, jobLabels: Record<string, string> = { pending: '等待中', processing: '迁移中', completed: '已完成', failed: '失败' }, actionLabels: Record<string, string> = { capacity_tombstone: '免费池容量清理', object_deleted: '已回收无引用对象', migration_verified: '迁移校验通过' }
const objectState = (v: string) => objectLabels[v] || v
const jobState = (v: string) => jobLabels[v] || v
const logAction = (v: string) => actionLabels[v] || v
async function refresh() { loading.value = true; error.value = ''; try { const result=await storagePools();pools.value=result.pools||[] } catch (e) { error.value = message(e) } finally { loading.value = false } }
async function checkHealth(item: StoragePool) { checking.value = item.poolKey; try { await storageHealth(item.poolKey); ElMessage.success('读取连接正常，未创建任何资源') } catch (e) { ElMessage.error(message(e)) } finally { checking.value = '' } }
async function loadObjects() { objectsLoading.value = true; error.value = ''; try { const result = await storageObjects(objectPool.value, objectPage.value, 10); objects.value = result.rows || []; objectTotal.value = Number(result.total || 0) } catch (e) { error.value = message(e) } finally { objectsLoading.value = false } }
async function loadFiles() { filesLoading.value = true; error.value = ''; try { const result = await storageFiles({ poolKey: filePool.value, query: fileQuery.value.trim(), userId: fileUserId.value || null, includeDeleted: includeDeleted.value, pageNum: filePage.value, pageSize: 10 }); files.value = result.rows || []; fileTotal.value = Number(result.total || 0); selectedFiles.value = [] } catch (e) { error.value = message(e) } finally { filesLoading.value = false } }
function resetFiles() { filePage.value = 1; void loadFiles() }
function showFiles(key: string) { filePool.value = key; tab.value = 'files'; resetFiles() }
function selectFiles(rows: StorageFile[]) { selectedFiles.value = rows }
const fileSelectable = (row: StorageFile) => row.storageState === 'ready' && Number(row.refCount) > 0
function resetObjects() { objectPage.value = 1; void loadObjects() }
function showObjects(key: string) { objectPool.value = key; tab.value = 'objects'; resetObjects() }
function selectObjects(rows: StorageObject[]) { selected.value = rows }
const selectable = (row: StorageObject) => row.storageState === 'ready' && Number(row.refCount) > 0
async function loadJobs() { jobsLoading.value = true; error.value = ''; try { const result = await storageMigrations(jobPage.value, 10); jobs.value = result.rows || []; jobTotal.value = Number(result.total || 0) } catch (e) { error.value = message(e) } finally { jobsLoading.value = false } }
async function loadLogs() { logsLoading.value = true; error.value = ''; try { const result = await storageLogs(logPage.value, 10); logs.value = result.rows || []; logTotal.value = Number(result.total || 0) } catch (e) { error.value = message(e) } finally { logsLoading.value = false } }
async function loadInstances() { if (!canIntegrations.value) return; instancesLoading.value = true; try { const config = await storageInstances(); instances.value = config?.r2 || []; quarkInstances.value = config?.quark || [] } catch (e) { error.value = message(e) } finally { instancesLoading.value = false } }
async function loadAssignments() { try { assignments.value = await storageAssignments() || [] } catch (e) { error.value = message(e) } }
function tabChanged(name: string | number) { if (name === 'files') void loadFiles(); if (name === 'objects') void loadObjects(); if (name === 'migrations') void loadJobs(); if (name === 'logs') void loadLogs(); if (name === 'connections') void loadInstances(); if (name === 'assignments') void loadAssignments() }
async function editPool(item?: StoragePool) { existingPool.value = !!item; originalReadOnly.value = !!item?.readOnly && Number(item?.objectCount || 0) > 0; Object.assign(poolForm, poolDefaults(), item || {}, { enabled: item ? !!item.enabled : true, readOnly: !!item?.readOnly, cleanupEnabled: !!item?.cleanupEnabled }); capacityGiB.value = Number(item?.capacityBytes || 0) / 1024 ** 3; poolDialog.value = true; await loadInstances() }
async function savePoolForm() { if (!poolForm.name.trim() || !/^[a-z0-9_]{1,32}$/.test(poolForm.poolKey) || (['s3', 'quark'].includes(poolForm.driver) && !poolForm.configRef)) { ElMessage.warning('请填写名称、有效标识和远端连接'); return } savingPool.value = true; try { await savePool({ ...poolForm, capacityBytes: Math.round(capacityGiB.value * 1024 ** 3) }); poolDialog.value = false; await refresh(); ElMessage.success('存储池配置已保存') } catch (e) { ElMessage.error(message(e)) } finally { savingPool.value = false } }
function editInstance(item?: StorageInstance) { existingInstance.value = !!item; Object.assign(instanceForm, instanceDefaults(), item || { legacyId: Math.max(0, ...instances.value.map(x => Number(x.legacyId))) + 1 }); instanceDialog.value = true }
async function saveInstance() { if (!instanceForm.endpoint.startsWith('https://') || !instanceForm.bucket.trim() || !instanceForm.objectPrefix.startsWith('rustpan/') || !instanceForm.accessKeyId || !instanceForm.secretAccessKey) { ElMessage.warning('请填写HTTPS端点、存储桶、RustPan前缀和访问密钥'); return } savingInstance.value = true; try { const rows = instances.value.map(x => ({ ...x })); const index = rows.findIndex(x => x.legacyId === instanceForm.legacyId); if (index >= 0) rows[index] = { ...instanceForm }; else rows.push({ ...instanceForm }); await saveStorageInstances({ r2: rows, quark: quarkInstances.value }); instanceDialog.value = false; instanceForm.accessKeyId = ''; instanceForm.secretAccessKey = ''; await loadInstances(); ElMessage.success('远端连接已加密保存') } catch (e) { ElMessage.error(message(e)) } finally { savingInstance.value = false } }
function editQuark(item?: QuarkInstance) { existingQuark.value = !!item; Object.assign(quarkForm, quarkDefaults(), item || { legacyId: Math.max(0, ...quarkInstances.value.map(x => Number(x.legacyId))) + 1 }); quarkDialog.value = true }
async function saveQuark() { if (!(quarkForm.endpoint.startsWith('https://') || /^http:\/\/127\.0\.0\.1:\d+\//.test(quarkForm.endpoint)) || !quarkForm.objectPrefix.startsWith('rustpan/') || !quarkForm.username || !quarkForm.password) { ElMessage.warning('请填写 WebDAV 地址、对象前缀和凭据；远端须 HTTPS'); return } savingQuark.value = true; try { const rows = quarkInstances.value.map(x => ({ ...x })); const index = rows.findIndex(x => x.legacyId === quarkForm.legacyId); if (index >= 0) rows[index] = { ...quarkForm }; else rows.push({ ...quarkForm }); await saveStorageInstances({ r2: instances.value, quark: rows }); quarkDialog.value = false; quarkForm.password = ''; await loadInstances(); ElMessage.success('夸克连接已加密保存') } catch (e) { ElMessage.error(message(e)) } finally { savingQuark.value = false } }
function openMigration() { migrationSelection.value = [...selected.value]; targetPool.value = ''; preflight.value = []; migrationResult.value = ''; migrationDialog.value = true }
function openFileMigration() { const unique = new Map<number, StorageObject>(); for (const row of selectedFiles.value) unique.set(row.objectId, { objectId: row.objectId, storagePool: row.storagePool, sha256: '', byteSize: row.byteSize, refCount: row.refCount, storageState: row.storageState, readOnly: row.readOnly, verifiedAt: null, createdAt: row.createdAt }); migrationSelection.value = [...unique.values()]; targetPool.value = ''; preflight.value = []; migrationResult.value = ''; migrationDialog.value = true }
async function checkMigration() { if (!targetPool.value) return; preflighting.value = true; preflight.value = []; for (const row of migrationSelection.value) { try { const result = await migrationPreflight(row.objectId, targetPool.value); preflight.value.push({ objectId: row.objectId, allowed: result.allowed, referenceCount: result.referenceCount }) } catch (e) { preflight.value.push({ objectId: row.objectId, allowed: false, error: message(e) }) } } preflighting.value = false }
async function queueMigration() { queueing.value = true; try { const result = await migrateObjects(preflight.value.filter(x => x.allowed).map(x => x.objectId), targetPool.value); migrationResult.value = `已加入 ${result.queued.length} 个任务，跳过 ${result.skipped.length} 个对象。可在迁移队列查看结果。`; preflight.value = []; ElMessage.success('迁移请求已处理'); await loadJobs() } catch (e) { ElMessage.error(message(e)) } finally { queueing.value = false } }
async function startCampaign() { const target = pools.value.find(p => p.poolKey === 'quark_r2_migrated' && p.driver === 'quark' && p.enabled && !p.readOnly); if (!target) { ElMessage.error('未找到可写入的夸克迁移池'); return } campaignStarting.value = true; try { const result = await startInactivePaidR2Campaign(target.poolKey); ElMessage.success(`迁移任务已启动：${result.eligibleObjects} 个对象，${bytes(Number(result.eligibleBytes))}`); await loadJobs() } catch (e) { ElMessage.error(message(e)) } finally { campaignStarting.value = false } }
async function retry(row: StorageMigration) { retrying.value = row.migrationId; try { await retryMigration(row.migrationId); await loadJobs(); ElMessage.success('已重新加入迁移队列') } catch (e) { ElMessage.error(message(e)) } finally { retrying.value = 0 } }
async function collect() { try { await ElMessageBox.confirm('回收超过缓冲时间的无引用对象。用户回收站、仍被引用的文件和只读对象会保留。', '回收无引用对象', { confirmButtonText: '开始回收', cancelButtonText: '取消', type: 'warning' }) } catch { return } collecting.value = true; try { const result = await storageGc(); gcResult.value = `已回收 ${result.removedObjects} 个无引用对象。`; await Promise.allSettled([refresh(), loadLogs()]) } catch (e) { ElMessage.error(message(e)) } finally { collecting.value = false } }
async function assign() { assigning.value = true; try { await saveStorageAssignment(assignment); await loadAssignments(); ElMessage.success('临时存储授权已保存') } catch (e) { ElMessage.error(message(e)) } finally { assigning.value = false } }
onMounted(() => { void refresh() })
</script>

<style scoped lang="scss">
.page-heading, .panel-tools, .record-title, .record-footer { display: flex; align-items: center; justify-content: space-between; gap: 12px 16px; }
.panel-tools { min-height: 36px; margin: 0 0 12px; }
.panel-tools p { margin: 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.panel-tools > .el-select { width: 220px; }
.panel-tools > div:not(.el-select, .el-input, .el-input-number) { display: flex; flex-wrap: wrap; gap: 8px; }
.panel-tools .el-button { margin: 0; }
.file-filters { flex-wrap: wrap; justify-content: flex-start; }
.file-filters > .el-select { width: 170px; }
.file-filters > .el-input { width: min(280px, 100%); }
.file-filters > .el-input-number { width: 170px; }
.notice { margin-bottom: 14px; }
.muted, .record p, .record-footer { color: var(--wy-muted); font-size: 13px; }

/* 存储池 */
.pool-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(310px, 1fr)); gap: var(--wy-gap); min-height: 120px; }
.pool-card { max-width: 640px; display: flex; flex-direction: column; min-width: 0; padding: 18px 20px 16px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.card-heading { display: flex; align-items: center; gap: 12px; }
.card-heading > div { flex: 1; min-width: 0; }
.card-heading h3 { margin: 0; font-size: 15px; font-weight: 600; line-height: 22px; overflow-wrap: anywhere; }
.card-heading .muted { display: block; line-height: 19px; }
.capacity { display: flex; align-items: baseline; gap: 6px; margin: 16px 0 8px; }
.capacity strong { font-size: 24px; font-weight: 650; line-height: 32px; letter-spacing: -.01em; font-variant-numeric: tabular-nums; }
.capacity span { color: var(--wy-muted); font-size: 13px; }
.pool-facts { display: flex; gap: 18px; margin: 12px 0 2px; color: var(--wy-muted); font-size: 13px; }
.pool-facts b { color: var(--wy-text); font-weight: 600; }
.form-note { margin: 4px 0 0; color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
.card-actions { display: flex; align-items: center; gap: 8px; margin-top: auto; padding-top: 14px; }
.card-actions .el-button { height: 32px; margin: 0; padding: 0 14px; border-radius: 9px; font-size: 13px; }
.card-actions > :last-child { margin-left: auto; }

/* 队列、回收、连接记录 */
.record-list { margin-bottom: 12px; padding: 4px 20px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.record { padding: 14px 0; border-top: 1px solid var(--wy-line); overflow-wrap: anywhere; }
.record:first-child { border-top: 0; }
.record strong { font-size: 14px; font-weight: 600; }
.record p { margin: 3px 0 0; line-height: 1.7; }
.record-title { justify-content: flex-start; }
.record-title > span { margin-left: auto; font-weight: 600; font-variant-numeric: tabular-nums; }
.record-footer { margin-top: 4px; }
.error-text { color: var(--wy-danger-ink) !important; }
.form-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0 18px; }
.switches { display: flex; gap: 30px; }
.assignment-form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 0 16px; margin-bottom: var(--wy-gap); padding: 18px 20px 2px; border-radius: var(--wy-r-lg); background: var(--wy-surface); box-shadow: var(--wy-shadow); }
.assignment-form .el-form-item { min-width: 170px; }
.assignment-form > .el-button { margin-bottom: 18px; }
.preflight { max-height: 300px; margin: 15px 0; overflow-y: auto; }
.preflight p { line-height: 1.8; }
.public-overview { margin: 12px 0 20px; padding: 16px 18px; border-radius: var(--wy-r-md); background: var(--wy-soft); }
.public-overview > div:first-child, .public-zones { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 16px; }
.public-overview > div:first-child { margin-bottom: 12px; }
.public-overview p, .public-zones { color: var(--wy-muted); font-size: 13px; line-height: 1.7; }
:deep(.storage-dialog) { max-width: calc(100vw - 28px); }
:deep(.el-select) { width: 100%; }
:deep(.el-input-number) { max-width: 100%; }
@media (max-width: 680px) {
  .panel-tools { align-items: stretch; flex-direction: column; }
  .panel-tools > :is(.el-select, .el-input, .el-input-number) { width: 100%; }
  .pool-grid { grid-template-columns: minmax(0, 1fr); }
  .pool-card { padding: 16px; border-radius: 16px; }
  .form-grid { grid-template-columns: 1fr; }
  .record-list { padding: 2px 16px; border-radius: 16px; }
  .record-footer { flex-wrap: wrap; }
  .assignment-form { display: block; padding: 16px; border-radius: 16px; }
}
</style>
