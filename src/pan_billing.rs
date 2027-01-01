//! Server-priced commerce, replayable fulfillment and transactional wallet accounting.
use crate::{App,AppError,Input,Result,auth::{self,Actor},data,db};
use axum::{Json,response::{IntoResponse,Response}};
use chrono::{NaiveDateTime,Utc,Months,Duration as ChronoDuration,Timelike};
use serde::Serialize;
use serde_json::{Value,json};
use sqlx::{MySql,Transaction,FromRow};
use std::time::Duration;

const GIB:i64=1_i64<<30;
const EXTENSION_STEP_GIB:i64=10;
const EXTENSION_STEP_BYTES:i64=EXTENSION_STEP_GIB*GIB;
const EXTENSION_STEP_MONTH_CENTS:i64=200;
const EXTENSION_MAX_GIB:i64=500;
const EXTENSION_MAX_MONTHS:i64=24;

#[derive(Clone,Serialize,FromRow)]
#[serde(rename_all="camelCase")]
pub struct Effective {
 pub group_id:i64,pub name:String,pub enabled:i8,pub allow_upload:i8,pub allow_delete:i8,pub allow_preview:i8,pub allow_api:i8,
 pub max_file_bytes:i64,pub max_storage_bytes:i64,pub max_active_uploads:i32,pub storage_pool:String,pub overage_cents_per_gib:i64,
 #[sqlx(default)] pub paid:bool,
}
const GROUP:&str="SELECT group_id,name,enabled,allow_upload,allow_delete,allow_preview,allow_api,max_file_bytes,max_storage_bytes,max_active_uploads,storage_pool,overage_cents_per_gib FROM pan_file_groups";
fn bad(s:&str)->AppError{AppError::bad(s)}
fn amount(v:&Value,key:&str,min:i64,max:i64)->Result<i64>{let n=v[key].as_i64().ok_or_else(||bad("金额和额度必须是整数"))?;if n<min||n>max{return Err(bad("金额或额度超出允许范围"))}Ok(n)}
fn text(v:&Value,key:&str,max:usize)->Result<String>{let s=db::scalar(&v[key]).trim().to_string();if s.is_empty()||s.chars().count()>max||s.chars().any(char::is_control){return Err(bad("名称或说明格式无效"))}Ok(s)}
fn key(s:&str)->Result<()>{if !(16..=64).contains(&s.len())||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){return Err(bad("请提供 16–64 位唯一请求标识"))}Ok(())}
fn flag(v:&Value,key:&str,default:bool)->i8{if v[key].as_bool().unwrap_or(default){1}else{0}}
async fn one_tx(tx:&mut Transaction<'_,MySql>,sql:&str,args:&[Value])->Result<Value>{db::query(sql,args).fetch_optional(&mut **tx).await?.map(db::row).transpose().map(|x|x.unwrap_or(Value::Null))}
async fn lock_user(tx:&mut Transaction<'_,MySql>,uid:i64)->Result<()>{
 // Acquire the serialization lock before the first consistent read. MySQL RR
 // otherwise retains a snapshot from before a concurrent purchase commits.
 let active:Option<i64>=sqlx::query_scalar("SELECT CAST(user_id AS SIGNED) FROM sys_user WHERE user_id=? AND status='0' AND delete_time IS NULL FOR UPDATE").bind(uid).fetch_optional(&mut **tx).await?;if active.is_none(){return Err(bad("账号不存在或已停用"))}
 // Lock the stable user row before INSERT IGNORE. Concurrent inserts against an
 // existing unique user_id otherwise both hold shared duplicate-key locks and
 // can deadlock while upgrading pan_user_storage to FOR UPDATE.
 sqlx::query("INSERT IGNORE INTO pan_user_storage(principal,user_id,group_id) VALUES(?,?,1)").bind(format!("u:{uid}")).bind(uid).execute(&mut **tx).await?;
 sqlx::query("SELECT principal FROM pan_user_storage WHERE user_id=? FOR UPDATE").bind(uid).fetch_one(&mut **tx).await?;
 Ok(())
}
pub async fn effective(app:&App,user_id:i64)->Result<Effective>{
 let mut tx=app.pool.begin().await?;let group:Option<i64>=sqlx::query_scalar("SELECT group_id FROM pan_user_storage WHERE user_id=?").bind(user_id).fetch_optional(&mut *tx).await?;
 let out=effective_in_tx(&mut tx,Some(user_id),group.unwrap_or(1)).await?;tx.commit().await?;Ok(out)
}
/// Call after locking the user's pan_user_storage row when used in a mutation.
pub async fn effective_in_tx(tx:&mut Transaction<'_,MySql>,user_id:Option<i64>,base_group_id:i64)->Result<Effective>{
 let member=if let Some(uid)=user_id{one_tx(tx,"SELECT m.* FROM pan_membership m JOIN sys_user u ON u.user_id=m.user_id JOIN pan_file_groups g ON g.group_id=m.group_id WHERE m.user_id=? AND m.status='active' AND m.starts_at<=NOW() AND (m.expires_at IS NULL OR m.expires_at>NOW()) AND g.enabled=1 AND u.status='0' AND u.delete_time IS NULL",&[json!(uid)]).await?}else{Value::Null};
 let gid=if member.is_null(){base_group_id}else{db::num(&member["groupId"])};
 let mut out:Effective=sqlx::query_as(&format!("{GROUP} WHERE group_id=?")).bind(gid).fetch_optional(&mut **tx).await?.ok_or_else(||bad("账号用户组不存在"))?;
 if !member.is_null(){out.paid=db::num(&member["paid"])==1;let limit=db::num(&member["uploadSize"]);if limit>0{out.max_file_bytes=if out.max_file_bytes>0{out.max_file_bytes.min(limit)}else{limit}}let storage=db::num(&member["storageBytes"]);if storage>0{out.max_storage_bytes=storage}out.max_storage_bytes=out.max_storage_bytes.checked_add(db::num(&member["addonStorageBytes"])).ok_or_else(||bad("会员扩展空间超限"))?}
 if !out.paid{out.storage_pool="free_local".into();out.overage_cents_per_gib=0;}
 Ok(out)
}
/// Only newly added over-quota bytes are charged. Existing files are never rebilled.
pub fn quote_overage(e:&Effective,used:i64,incoming:i64)->Result<i64>{
 if incoming<0||used<0{return Err(bad("空间统计无效"))}if e.max_storage_bytes==0{return Ok(0)}
 let after=used.checked_add(incoming).ok_or_else(||bad("空间统计超限"))?;if after<=e.max_storage_bytes{return Ok(0)}
 if !e.paid||e.overage_cents_per_gib<=0{return Err(bad("账号空间不足，请清理文件或购买有效付费套餐"))}
 let billable=(after-e.max_storage_bytes).max(0)-(used-e.max_storage_bytes).max(0);
 let cents=((billable as i128)*(e.overage_cents_per_gib as i128)+(1_i128<<29))/(1_i128<<30);
 i64::try_from(cents).map_err(|_|bad("超额费用超限"))
}
pub(crate) async fn wallet_entry(tx:&mut Transaction<'_,MySql>,uid:i64,delta:i64,event:&str,kind:&str,source:&str,actor:Option<i64>,note:&str)->Result<i64>{
 sqlx::query("INSERT IGNORE INTO pan_wallet(user_id) VALUES(?)").bind(uid).execute(&mut **tx).await?;
 let balance:i64=sqlx::query_scalar("SELECT balance_cents FROM pan_wallet WHERE user_id=? FOR UPDATE").bind(uid).fetch_one(&mut **tx).await?;
 let previous=one_tx(tx,"SELECT delta_cents,balance_after FROM pan_wallet_ledger WHERE user_id=? AND event_key=? FOR UPDATE",&[json!(uid),json!(event)]).await?;
 if !previous.is_null(){if db::num(&previous["deltaCents"])!=delta{return Err(bad("账务事件参数冲突"))}return Ok(db::num(&previous["balanceAfter"]))}
 let next=balance.checked_add(delta).filter(|v|*v>=0&&*v<=100_000_000_000).ok_or_else(||bad("余额不足或超过钱包上限"))?;
 sqlx::query("UPDATE pan_wallet SET balance_cents=? WHERE user_id=?").bind(next).bind(uid).execute(&mut **tx).await?;
 sqlx::query("INSERT INTO pan_wallet_ledger(user_id,delta_cents,balance_after,event_key,kind,source_ref,actor_user_id,note) VALUES(?,?,?,?,?,?,?,?)").bind(uid).bind(delta).bind(next).bind(event).bind(kind).bind(source).bind(actor).bind(note).execute(&mut **tx).await?;Ok(next)
}
pub async fn charge_upload_in_tx(tx:&mut Transaction<'_,MySql>,user_id:Option<i64>,upload_id:&str,e:&Effective,used:i64,incoming:i64)->Result<i64>{
 let charge=quote_overage(e,used,incoming)?;if charge>0{let uid=user_id.ok_or_else(||bad("匿名上传不能使用余额"))?;wallet_entry(tx,uid,-charge,&format!("upload:{upload_id}"),"upload_overage",upload_id,Some(uid),"新增文件超额空间").await?;}Ok(charge)
}
fn end_time(start:NaiveDateTime,unit:&str,count:i64)->Result<Option<NaiveDateTime>>{
 if unit=="permanent"{return Ok(None)}let result=match unit{"day"=>start.checked_add_signed(ChronoDuration::days(count)),"month"=>u32::try_from(count).ok().and_then(|v|start.checked_add_months(Months::new(v))),"year"=>u32::try_from(count*12).ok().and_then(|v|start.checked_add_months(Months::new(v))),_=>None};result.map(Some).ok_or_else(||bad("套餐有效期超限"))
}
fn remaining_billing_months(now:NaiveDateTime,expires:NaiveDateTime)->Result<i64>{
 if expires<=now{return Err(bad("当前会员有效期无效"))}let mut cursor=now;for months in 1..=1200{cursor=cursor.checked_add_months(Months::new(1)).ok_or_else(||bad("会员有效期超限"))?;if cursor>=expires{return Ok(months)}}Err(bad("会员有效期超限"))
}
fn extension_inputs(v:&Value)->Result<(i64,i64)>{
 let storage=v["storageGib"].as_i64().unwrap_or(0);let months=v["months"].as_i64().unwrap_or(0);
 if storage==0&&months==0{return Err(bad("请选择扩展空间或续期时长"))}
 if storage<0||storage>EXTENSION_MAX_GIB||storage%EXTENSION_STEP_GIB!=0{return Err(bad("扩展空间须为10–500 GiB，并按10 GiB递增"))}
 if !(0..=EXTENSION_MAX_MONTHS).contains(&months){return Err(bad("续期时长须为1–24个月"))}Ok((storage,months))
}
fn extension_query(i:&Input)->Result<Value>{let parse=|key:&str|{let value=i.s(key);if value.is_empty(){Ok(0)}else{value.parse::<i64>().map_err(|_|bad("扩展数量格式无效"))}};Ok(json!({"storageGib":parse("storageGib")?,"months":parse("months")?}))}
fn extension_cost(current_bytes:i64,remaining_months:i64,storage_gib:i64,months:i64)->Result<(i64,i64,i64,i64)>{
 if current_bytes<=0||remaining_months<1{return Err(bad("当前会员空间或有效期无效"))}
 let added=storage_gib.checked_mul(GIB).ok_or_else(||bad("扩展空间超限"))?;let total=current_bytes.checked_add(added).ok_or_else(||bad("扩展空间超限"))?;
 let storage_steps=storage_gib/EXTENSION_STEP_GIB;let total_steps=total.checked_add(EXTENSION_STEP_BYTES-1).ok_or_else(||bad("扩展空间超限"))?/EXTENSION_STEP_BYTES;
 let storage_cents=(storage_steps as i128)*(remaining_months as i128)*(EXTENSION_STEP_MONTH_CENTS as i128);
 let duration_cents=(total_steps as i128)*(months as i128)*(EXTENSION_STEP_MONTH_CENTS as i128);let total_cents=storage_cents+duration_cents;
 let convert=|v:i128|i64::try_from(v).ok().filter(|n|*n<=100_000_000).ok_or_else(||bad("扩展订单金额超限"));Ok((added,convert(storage_cents)?,convert(duration_cents)?,convert(total_cents)?))
}
async fn extension_quote_in_tx(tx:&mut Transaction<'_,MySql>,uid:i64,v:&Value)->Result<Value>{
 let(storage_gib,months)=extension_inputs(v)?;let member=one_tx(tx,"SELECT * FROM pan_membership WHERE user_id=? FOR UPDATE",&[json!(uid)]).await?;
 let now=Utc::now().naive_utc().with_nanosecond(0).unwrap();let expires=member["expiresAt"].as_str().and_then(|s|NaiveDateTime::parse_from_str(s,"%Y-%m-%d %H:%M:%S").ok());
 if member.is_null()||member["status"]!="active"||db::num(&member["paid"])!=1||expires.is_none_or(|v|v<=now){return Err(bad("自定义扩展仅供当前有效的付费会员使用"))}
 let expires=expires.unwrap();let remaining=remaining_billing_months(now,expires)?;
 let effective=effective_in_tx(tx,Some(uid),db::num(&member["groupId"])).await?;let(added,storage_cents,duration_cents,total_cents)=extension_cost(effective.max_storage_bytes,remaining,storage_gib,months)?;
 let new_expiry=end_time(expires,"month",months)?.unwrap_or(expires);let name=if storage_gib>0&&months>0{format!("自定义扩展 +{storage_gib} GiB / +{months}个月")}else if storage_gib>0{format!("空间扩展 +{storage_gib} GiB")}else{format!("会员续期 +{months}个月")};
 Ok(json!({"name":name,"storageGib":storage_gib,"months":months,"stepGib":EXTENSION_STEP_GIB,"stepMonthCents":EXTENSION_STEP_MONTH_CENTS,"remainingBillingMonths":remaining,"currentStorageBytes":effective.max_storage_bytes,"addedStorageBytes":added,"newStorageBytes":effective.max_storage_bytes+added,"currentExpiresAt":expires.format("%Y-%m-%d %H:%M:%S").to_string(),"newExpiresAt":new_expiry.format("%Y-%m-%d %H:%M:%S").to_string(),"storageCents":storage_cents,"durationCents":duration_cents,"totalCents":total_cents}))
}
async fn apply_extension(tx:&mut Transaction<'_,MySql>,uid:i64,order:&str,s:&Value)->Result<()>{
 let member=one_tx(tx,"SELECT * FROM pan_membership WHERE user_id=? FOR UPDATE",&[json!(uid)]).await?;let now=Utc::now().naive_utc().with_nanosecond(0).unwrap();let expires=member["expiresAt"].as_str().and_then(|v|NaiveDateTime::parse_from_str(v,"%Y-%m-%d %H:%M:%S").ok());
 if member.is_null()||member["status"]!="active"||db::num(&member["paid"])!=1||expires.is_none_or(|v|v<=now){return Err(bad("会员已失效，扩展订单不能自动发放，请联系管理员"))}
 let added=db::num(&s["addedStorageBytes"]);let months=db::num(&s["months"]);if added<0||added>EXTENSION_MAX_GIB*GIB||added%EXTENSION_STEP_BYTES!=0||!(0..=EXTENSION_MAX_MONTHS).contains(&months)||added==0&&months==0{return Err(bad("扩展权益快照无效"))}
 let old_expiry=expires.unwrap();let new_expiry=end_time(old_expiry,"month",months)?.unwrap_or(old_expiry);
 sqlx::query("UPDATE pan_membership SET addon_storage_bytes=addon_storage_bytes+?,expires_at=?,last_order_id=? WHERE user_id=?").bind(added).bind(new_expiry).bind(order).bind(uid).execute(&mut **tx).await?;Ok(())
}
async fn event(tx:&mut Transaction<'_,MySql>,uid:i64,order:Option<&str>,event_key:&str,action:&str,actor:Option<i64>,detail:Value)->Result<()>{
 sqlx::query("INSERT INTO pan_billing_event(event_key,user_id,order_id,action,actor_user_id,detail_json) VALUES(?,?,?,?,?,?)").bind(event_key).bind(uid).bind(order).bind(action).bind(actor).bind(detail.to_string()).execute(&mut **tx).await?;Ok(())
}
async fn grant(tx:&mut Transaction<'_,MySql>,uid:i64,order:&str,s:&Value,cycles:i64,paid:bool)->Result<()> {
 let gid=db::num(&s["groupId"]);let group:Option<(i8,String)>=sqlx::query_as("SELECT enabled,storage_pool FROM pan_file_groups WHERE group_id=?").bind(gid).fetch_optional(&mut **tx).await?;let Some((enabled,target_pool))=group else{return Err(bad("套餐用户组不存在，需管理员核对"))};if enabled!=1{return Err(bad("套餐用户组已停用，需管理员核对"))}
 let old=one_tx(tx,"SELECT * FROM pan_membership WHERE user_id=? FOR UPDATE",&[json!(uid)]).await?;
 let now=Utc::now().naive_utc().with_nanosecond(0).unwrap();let old_end=old["expiresAt"].as_str().and_then(|s|NaiveDateTime::parse_from_str(s,"%Y-%m-%d %H:%M:%S").ok());
 let active=old["status"]=="active"&&(old["expiresAt"].is_null()||old_end.is_some_and(|v|v>now));
 let stack=active&&db::num(&old["groupId"])==gid&&db::num(&s["stackable"])==1;
 let permanent=stack&&old["expiresAt"].is_null();let starts=if stack{old_end.unwrap_or(now)}else{now};
 let count=db::num(&s["periodCount"]).checked_mul(cycles).ok_or_else(||bad("套餐周期超限"))?;
 let expires=if permanent{None}else{end_time(starts,&db::scalar(&s["periodUnit"]),count)?};
 sqlx::query("UPDATE pan_paid_file_migration SET status='cancelled',lease_until=NULL,last_error='会员已续期，取消普通存储迁移' WHERE user_id=? AND target_pool='free_local' AND status IN('pending','processing','failed')").bind(uid).execute(&mut **tx).await?;
 sqlx::query("INSERT INTO pan_membership(user_id,group_id,plan_id,status,starts_at,expires_at,paid,upload_size,storage_bytes,last_order_id) VALUES(?,?,?,'active',?,?,?,?,?,?) ON DUPLICATE KEY UPDATE group_id=VALUES(group_id),plan_id=VALUES(plan_id),status='active',starts_at=VALUES(starts_at),expires_at=VALUES(expires_at),paid=VALUES(paid),upload_size=VALUES(upload_size),storage_bytes=VALUES(storage_bytes),last_order_id=VALUES(last_order_id)")
 .bind(uid).bind(gid).bind(db::num(&s["planId"])).bind(now).bind(expires).bind(if paid{1_i8}else{0_i8}).bind(db::num(&s["uploadSize"])).bind(db::num(&s["storageBytes"])).bind(order).execute(&mut **tx).await?;
 // Protection and entitlement are committed together. Cleanup excludes every
 // queued row, including failed rows, so migration trouble can never turn a
 // successful purchase into deletion of the customer's existing files.
 if paid&&target_pool!="free_local"{
  let writable:Option<i8>=sqlx::query_scalar("SELECT CAST(enabled=1 AND read_only=0 AND paid_only=1 AS SIGNED) FROM pan_storage_pool WHERE pool_key=?").bind(&target_pool).fetch_optional(&mut **tx).await?;
  if writable!=Some(1){return Err(bad("套餐存储池不可写，权益尚未发放"))}
  sqlx::query("INSERT INTO pan_paid_file_migration(file_id,user_id,target_pool,source_object_id) SELECT f.file_id,?,?,f.object_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.user_id=? AND f.deleted_at IS NULL AND o.storage_pool<>? ON DUPLICATE KEY UPDATE user_id=VALUES(user_id),target_pool=VALUES(target_pool),source_object_id=VALUES(source_object_id),target_object_id=NULL,status='pending',attempts=0,lease_until=NULL,available_at=NOW(),last_error='',protected_at=NOW(),completed_at=NULL")
   .bind(uid).bind(&target_pool).bind(uid).bind(&target_pool).execute(&mut **tx).await?;
 }
 Ok(())
}
async fn fulfill_locked(tx:&mut Transaction<'_,MySql>,order:&Value)->Result<()> {
 if order["status"]=="fulfilled"{return Ok(())}
 let uid=db::num(&order["userId"]);let id=db::scalar(&order["orderId"]);let cents=db::num(&order["amountCents"]);let pay=db::scalar(&order["payType"]);let kind=db::scalar(&order["kind"]);
 if !["wallet","free","redeem","admin"].contains(&pay.as_str()){
  let received=one_tx(tx,"SELECT status,amount_cents,create_by FROM sys_payment_order WHERE out_trade_no=?",&[order["gatewayOrder"].clone()]).await?;
  if received["status"]!="paid"{return Err(bad("支付尚未确认，请稍后核对原订单"))}
  if db::num(&received["amountCents"])!=cents||db::num(&received["createBy"])!=uid{return Err(bad("收款与业务订单不一致"))}
 }
 let s:Value=serde_json::from_str(&db::scalar(&order["snapshotJson"])).map_err(|_|bad("订单权益快照损坏"))?;
 if kind=="recharge"{wallet_entry(tx,uid,cents,&format!("order:{id}"),"recharge",&id,Some(uid),"钱包充值").await?;}
 else if kind=="plan"||kind=="bundle"{
  if kind=="bundle"{let bonus=db::num(&s["redeemBalanceCents"]);if pay!="redeem"||bonus<=0{return Err(bad("组合兑换快照无效"))}wallet_entry(tx,uid,bonus,&format!("order:{id}:bonus"),"redeem_bonus",&id,Some(uid),"组合兑换余额").await?;}
  if pay=="wallet"&&cents>0{wallet_entry(tx,uid,-cents,&format!("order:{id}"),"plan_purchase",&id,Some(uid),"购买套餐").await?;}
  let paid=db::num(&s["isPaid"])==1&&(cents>0||pay=="redeem"||pay=="admin");
  grant(tx,uid,&id,&s,db::num(&order["cycles"]),paid).await?;
 }else if kind=="extension"{
  if pay=="wallet"&&cents>0{wallet_entry(tx,uid,-cents,&format!("order:{id}"),"extension_purchase",&id,Some(uid),"购买自定义扩展").await?;}
  apply_extension(tx,uid,&id,&s).await?;
 }else{return Err(bad("未知业务类型"))}
 event(tx,uid,Some(&id),&format!("fulfilled:{id}"),"fulfilled",Some(uid),json!({"kind":kind,"amountCents":cents,"payType":pay,"snapshot":s})).await?;
 sqlx::query("UPDATE pan_billing_order SET status='fulfilled',paid_at=COALESCE(paid_at,NOW()),fulfilled_at=NOW(),last_error='' WHERE order_id=?").bind(&id).execute(&mut **tx).await?;Ok(())
}
pub async fn fulfill(app:&App,id:&str)->Result<()> {
 let user:Option<i64>=sqlx::query_scalar("SELECT user_id FROM pan_billing_order WHERE order_id=?").bind(id).fetch_optional(&app.pool).await?;let uid=user.ok_or_else(AppError::missing)?;
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,uid).await?;
 let order=one_tx(&mut tx,"SELECT * FROM pan_billing_order WHERE order_id=? FOR UPDATE",&[json!(id)]).await?;fulfill_locked(&mut tx,&order).await?;tx.commit().await?;
 if let Err(error)=queue_order_notice(app,id).await{tracing::warn!(status=error.0.as_u16(),"order mail notification deferred")}
 Ok(())
}
fn pay_type(s:&str)->Result<String>{let v=match s.to_ascii_lowercase().as_str(){"wx"|"wechat"|"weixin"|"wxpay"=>"wxpay","ali"|"alipay"=>"alipay","qq"|"qqpay"=>"qqpay","wallet"=>"wallet",_=>return Err(bad("支付方式无效"))};Ok(v.into())}
async fn methods(app:&App)->Result<Vec<Value>>{let cfg=crate::extra::settings(app,"payment",false).await?;Ok(if cfg["enabled"]==true{cfg["enabledPayTypes"].as_array().cloned().unwrap_or_default()}else{vec![]})}
fn public_order(mut row:Value)->Value{if let Some(o)=row.as_object_mut(){o.remove("requestHash");o.remove("requestKey");if let Some(Value::String(s))=o.remove("snapshotJson"){o.insert("snapshot".into(),serde_json::from_str(&s).unwrap_or(Value::Null));}}row}
async fn order_view(app:&App,id:&str,uid:Option<i64>)->Result<Value>{
 let row=db::one(&app.pool,"SELECT o.*,p.pay_info,p.status AS gateway_status FROM pan_billing_order o LEFT JOIN sys_payment_order p ON p.out_trade_no=o.gateway_order WHERE o.order_id=? AND (? IS NULL OR o.user_id=?)",&[json!(id),json!(uid),json!(uid)]).await?;if row.is_null(){return Err(AppError::missing())}Ok(public_order(row))
}
async fn insert_order(tx:&mut Transaction<'_,MySql>,id:&str,uid:i64,request:&str,hash:&str,kind:&str,snapshot:&Value,cycles:i64,cents:i64,pay:&str)->Result<()> {
 let gateway=if ["wallet","free","redeem","admin"].contains(&pay){None}else{Some(format!("RP{id}"))};
 sqlx::query("INSERT INTO pan_billing_order(order_id,user_id,request_key,request_hash,kind,plan_id,cycles,amount_cents,pay_type,gateway_order,snapshot_json) VALUES(?,?,?,?,?,?,?,?,?,?,?)")
 .bind(id).bind(uid).bind(request).bind(hash).bind(kind).bind(snapshot["planId"].as_i64()).bind(cycles).bind(cents).bind(pay).bind(gateway).bind(snapshot.to_string()).execute(&mut **tx).await?;Ok(())
}
async fn checkout(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let request=i.s("requestKey");key(&request)?;let kind=i.s("kind");let pay=pay_type(&i.s("payType"))?;
 let cycles=i.body["cycles"].as_i64().unwrap_or(1);if !(1..=24).contains(&cycles){return Err(bad("周期数量必须为 1–24"))}
 let hash=auth::token_hash(&json!({"kind":kind,"pay":pay,"cycles":cycles,"planId":i.body["planId"],"amountCents":i.body["amountCents"],"storageGib":i.body["storageGib"],"months":i.body["months"]}).to_string());
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,a.id()).await?;
 let existing=one_tx(&mut tx,"SELECT order_id,request_hash FROM pan_billing_order WHERE user_id=? AND request_key=? FOR UPDATE",&[json!(a.id()),json!(request)]).await?;
 if !existing.is_null(){if existing["requestHash"]!=hash{return Err(bad("请求标识已用于不同订单"))}tx.commit().await?;return order_view(app,&db::scalar(&existing["orderId"]),Some(a.id())).await}
 if kind=="extension"||kind=="plan"{let sql=if kind=="extension"{"SELECT COUNT(*) FROM pan_billing_order WHERE user_id=? AND status='pending' AND kind IN('plan','extension')"}else{"SELECT COUNT(*) FROM pan_billing_order WHERE user_id=? AND status='pending' AND kind='extension'"};let conflict:i64=sqlx::query_scalar(sql).bind(a.id()).fetch_one(&mut *tx).await?;if conflict>0{return Err(bad("已有待支付的权益订单，请先完成或核对原订单"))}}
 let (snapshot,cents)=match kind.as_str(){
  "plan"=>{let plan=one_tx(&mut tx,"SELECT p.* FROM pan_billing_plan p JOIN pan_file_groups g ON g.group_id=p.group_id WHERE p.plan_id=? AND p.enabled=1 AND g.enabled=1 FOR UPDATE",&[i.body["planId"].clone()]).await?;if plan.is_null(){return Err(bad("套餐不存在或暂未开放"))}if plan["periodUnit"]=="permanent"&&cycles!=1{return Err(bad("永久套餐只需购买一次"))}let n=db::num(&plan["priceCents"]).checked_mul(cycles).filter(|n|*n<=100_000_000).ok_or_else(||bad("订单金额超限"))?;(plan,n)},
  "extension"=>{if cycles!=1{return Err(bad("自定义扩展周期参数无效"))}let quote=extension_quote_in_tx(&mut tx,a.id(),&i.body).await?;let cents=db::num(&quote["totalCents"]);(quote,cents)},
  "recharge"=>{if pay=="wallet"||cycles!=1{return Err(bad("充值须选择在线支付"))}(json!({"name":"余额充值"}),amount(&i.body,"amountCents",100,1_000_000)?)},
  _=>return Err(bad("商品类型无效")),
 };
 if let Some(max)=i.body["maxAmountCents"].as_i64(){if max<cents{return Err(bad("套餐价格已变化并超过确认金额，请重新查看套餐"))}}
 let pay=if cents==0{"free".into()}else{pay};
 if !["wallet","free"].contains(&pay.as_str())&&!methods(app).await?.contains(&json!(pay)){return Err(bad("该支付方式未启用，请选择其它方式"))}
 let id=auth::random_hex(16);insert_order(&mut tx,&id,a.id(),&request,&hash,&kind,&snapshot,cycles,cents,&pay).await?;
 if pay=="wallet"||pay=="free"{let row=one_tx(&mut tx,"SELECT * FROM pan_billing_order WHERE order_id=?",&[json!(id)]).await?;fulfill_locked(&mut tx,&row).await?;tx.commit().await?;if let Err(error)=queue_order_notice(app,&id).await{tracing::warn!(status=error.0.as_u16(),"order mail notification deferred")}return order_view(app,&id,Some(a.id())).await}
 tx.commit().await?;
 let gateway=crate::payment::create_business(app,a,i,&format!("RP{id}"),cents,&db::scalar(&snapshot["name"]),&pay).await;
 if gateway.is_err(){sqlx::query("UPDATE pan_billing_order SET last_error='网关结果未确定，请核对原订单，勿重复购买' WHERE order_id=?").bind(&id).execute(&app.pool).await?;}
 order_view(app,&id,Some(a.id())).await
}
async fn query_order(app:&App,a:&Actor,id:&str,manage:bool)->Result<Value>{
 let row=order_view(app,id,if manage{None}else{Some(a.id())}).await?;
 if row["status"]!="fulfilled"{
  let number=db::scalar(&row["gatewayOrder"]);if !number.is_empty(){crate::payment::reconcile_business(app,&number).await?;}
  fulfill(app,id).await?;
 }
 order_view(app,id,if manage{None}else{Some(a.id())}).await
}
async fn queue_order_notice(app:&App,id:&str)->Result<bool>{
 let cfg=crate::extra::settings(app,"mail",false).await?;if cfg["enabled"]!=true{return Ok(false)}crate::mail::validate(&cfg)?;
 let recipient=["adminNotifyEmail","testRecipient","fromEmail"].into_iter().map(|key|db::scalar(&cfg[key])).find(|value|!value.is_empty()).unwrap_or_default();if recipient.is_empty(){return Ok(false)}
 let row=db::one(&app.pool,"SELECT o.order_id,o.user_id,o.kind,o.amount_cents,o.pay_type,o.snapshot_json,o.fulfilled_at,u.user_name,u.nick_name FROM pan_billing_order o JOIN sys_user u ON u.user_id=o.user_id WHERE o.order_id=? AND o.status='fulfilled' AND o.amount_cents>0 AND o.pay_type NOT IN('free','redeem','admin')",&[json!(id)]).await?;if row.is_null(){return Ok(false)}
 let snapshot:Value=serde_json::from_str(&db::scalar(&row["snapshotJson"])).unwrap_or(Value::Null);let item=if db::scalar(&snapshot["name"]).is_empty(){match db::scalar(&row["kind"]).as_str(){"recharge"=>"余额充值".into(),"extension"=>"自定义扩展".into(),_=>"套餐订单".into()}}else{db::scalar(&snapshot["name"])};
 let site=crate::extra::settings(app,"site",true).await?;let title=db::scalar(&site["title"]);let display=if db::scalar(&row["nickName"]).trim().is_empty(){db::scalar(&row["userName"])}else{db::scalar(&row["nickName"])};let cents=db::num(&row["amountCents"]);
 let subject=format!("[{title}] 用户订单支付成功 ¥{}.{:02}",cents/100,cents.abs()%100);
 let body=format!("用户：{display}（{}，ID: {}）\n商品：{item}\n金额：¥{}.{:02}\n支付方式：{}\n订单号：{}\n完成时间：{}\n\n该通知由系统在权益履约成功后自动发送。",db::scalar(&row["userName"]),db::num(&row["userId"]),cents/100,cents.abs()%100,db::scalar(&row["payType"]),db::scalar(&row["orderId"]),db::scalar(&row["fulfilledAt"]));
 let mut tx=app.pool.begin().await?;let inserted=sqlx::query("INSERT IGNORE INTO pan_order_mail_notice(order_id,user_id,status) VALUES(?,?,'queued')").bind(id).bind(db::num(&row["userId"])).execute(&mut *tx).await?.rows_affected();if inserted==0{tx.commit().await?;return Ok(false)}
 let mail_id=crate::pan_accounts::queue_message_tx(app,&mut tx,db::num(&row["userId"]),"order_paid_admin",&recipient,&subject,&body).await?;sqlx::query("UPDATE pan_order_mail_notice SET outbox_mail_id=? WHERE order_id=?").bind(mail_id).bind(id).execute(&mut *tx).await?;tx.commit().await?;Ok(true)
}
async fn queue_order_notices_once(app:&App)->Result<i64>{let ids:Vec<String>=sqlx::query_scalar("SELECT o.order_id FROM pan_billing_order o LEFT JOIN pan_order_mail_notice n ON n.order_id=o.order_id WHERE o.status='fulfilled' AND o.amount_cents>0 AND o.pay_type NOT IN('free','redeem','admin') AND n.order_id IS NULL ORDER BY o.fulfilled_at,o.order_id LIMIT 20").fetch_all(&app.pool).await?;let mut queued=0;for id in ids{if crate::drain::stopping(){break;}if queue_order_notice(app,&id).await?{queued+=1}}Ok(queued)}
async fn expire_memberships_once(app:&App)->Result<i64>{
 let ids:Vec<i64>=sqlx::query_scalar("SELECT CAST(user_id AS SIGNED) FROM pan_membership WHERE status='active' AND paid=1 AND expires_at IS NOT NULL AND expires_at<=NOW() ORDER BY expires_at,user_id LIMIT 20").fetch_all(&app.pool).await?;let mut expired=0;
 for uid in ids{if crate::drain::stopping(){break;}let mut tx=app.pool.begin().await?;sqlx::query("INSERT IGNORE INTO pan_user_storage(principal,user_id,group_id) VALUES(?,?,1)").bind(format!("u:{uid}")).bind(uid).execute(&mut *tx).await?;sqlx::query("SELECT principal FROM pan_user_storage WHERE user_id=? FOR UPDATE").bind(uid).fetch_one(&mut *tx).await?;let member=one_tx(&mut tx,"SELECT * FROM pan_membership WHERE user_id=? AND status='active' AND paid=1 AND expires_at IS NOT NULL AND expires_at<=NOW() FOR UPDATE",&[json!(uid)]).await?;if member.is_null(){tx.commit().await?;continue}
  sqlx::query("INSERT INTO pan_paid_file_migration(file_id,user_id,target_pool,source_object_id) SELECT f.file_id,?,'free_local',f.object_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id JOIN pan_storage_pool p ON p.pool_key=o.storage_pool WHERE f.user_id=? AND f.deleted_at IS NULL AND p.paid_only=1 AND p.read_only=0 ON DUPLICATE KEY UPDATE user_id=VALUES(user_id),target_pool='free_local',source_object_id=VALUES(source_object_id),target_object_id=NULL,status='pending',attempts=0,lease_until=NULL,available_at=NOW(),last_error='',protected_at=NOW(),completed_at=NULL").bind(uid).bind(uid).execute(&mut *tx).await?;
  sqlx::query("UPDATE pan_membership SET status='expired' WHERE user_id=? AND status='active'").bind(uid).execute(&mut *tx).await?;event(&mut tx,uid,None,&format!("expired:{uid}:{}",db::scalar(&member["expiresAt"]).replace([' ',':'],"")),"expired",None,json!({"expiresAt":member["expiresAt"],"targetPool":"free_local"})).await?;tx.commit().await?;expired+=1}
 Ok(expired)
}
pub fn start(app:App){crate::drain::spawn(async move{let mut timer=tokio::time::interval(Duration::from_secs(15));while crate::drain::tick(&mut timer).await {if let Err(e)=replay_once(&app).await{tracing::warn!(status=e.0.as_u16(),"billing replay failed");}if crate::drain::stopping(){break;}if let Err(e)=queue_order_notices_once(&app).await{tracing::warn!(status=e.0.as_u16(),"order mail notification scan deferred");}if crate::drain::stopping(){break;}if let Err(e)=expire_memberships_once(&app).await{tracing::warn!(status=e.0.as_u16(),"membership expiry processing deferred");}}});}
pub async fn replay_once(app:&App)->Result<i64>{
 let ids:Vec<String>=sqlx::query_scalar("SELECT o.order_id FROM pan_billing_order o JOIN sys_payment_order p ON p.out_trade_no=o.gateway_order WHERE o.status='pending' AND p.status='paid' AND o.attempts<5 ORDER BY o.created_at LIMIT 50").fetch_all(&app.pool).await?;let mut done=0;
 for id in ids{if crate::drain::stopping(){break;}match fulfill(app,&id).await{Ok(())=>done+=1,Err(_)=>{sqlx::query("UPDATE pan_billing_order SET attempts=attempts+1,last_error='已收款，权益发放待核对；可安全重放' WHERE order_id=? AND status='pending'").bind(&id).execute(&app.pool).await?;}}}Ok(done)
}
async fn cancel(app:&App,uid:i64,actor:i64)->Result<()> {
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,uid).await?;
 let old=one_tx(&mut tx,"SELECT * FROM pan_membership WHERE user_id=? FOR UPDATE",&[json!(uid)]).await?;if old.is_null(){return Err(AppError::missing())}
 if old["status"]=="active"{sqlx::query("UPDATE pan_membership SET status='cancelled' WHERE user_id=?").bind(uid).execute(&mut *tx).await?;event(&mut tx,uid,None,&format!("cancel:{}",auth::random_hex(16)),"cancelled",Some(actor),old).await?;}tx.commit().await?;Ok(())
}
fn normalized_code(s:&str)->Result<String>{
 let value=s.trim().replace([' ','-'],"").to_ascii_uppercase();
 if value.is_empty()||value.len()>64||!value.bytes().all(|v|v.is_ascii_alphanumeric()){return Err(bad("兑换码须为1至64位字母或数字，可含分隔空格或横线"))}Ok(value)
}
async fn redeem(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let code=normalized_code(&i.s("code"))?;let supplied=i.s("claimKey");if !supplied.is_empty(){key(&supplied)?;}let claim=if supplied.is_empty(){"legacy_once"}else{supplied.as_str()};
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,a.id()).await?;
 let c=one_tx(&mut tx,"SELECT * FROM pan_redeem_code WHERE code_hash=? FOR UPDATE",&[json!(auth::token_hash(&code))]).await?;if c.is_null(){return Err(bad("兑换码无效"))}
 // Without a claim key, preserve legacy callers' once-per-user idempotency.
 let prior=one_tx(&mut tx,"SELECT order_id FROM pan_redeem_use WHERE code_id=? AND user_id=? AND (?='legacy_once' OR claim_key=?) ORDER BY created_at,order_id LIMIT 1 FOR UPDATE",&[c["codeId"].clone(),json!(a.id()),json!(claim),json!(claim)]).await?;
 if !prior.is_null(){tx.commit().await?;return order_view(app,&db::scalar(&prior["orderId"]),Some(a.id())).await}
 let now=Utc::now().naive_utc();let parse=|v:&Value|v.as_str().and_then(|s|NaiveDateTime::parse_from_str(s,"%Y-%m-%d %H:%M:%S").ok());
 if db::num(&c["enabled"])!=1||parse(&c["startsAt"]).is_some_and(|v|v>now)||parse(&c["expiresAt"]).is_some_and(|v|v<=now){return Err(bad("兑换码已停用、尚未开始或已过期"))}
 let used:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_redeem_use WHERE code_id=? AND user_id=?").bind(db::num(&c["codeId"])).bind(a.id()).fetch_one(&mut *tx).await?;
 let maximum=db::num(&c["maxUses"]);let per=db::num(&c["perUserLimit"]);
 if maximum>0&&db::num(&c["usedCount"])>=maximum||per>0&&used>=per{return Err(bad("兑换码总次数或本账号次数已用完"))}
 let snap:Value=serde_json::from_str(&db::scalar(&c["snapshotJson"])).map_err(|_|bad("兑换权益快照无效"))?;
 if ["plan","bundle"].contains(&db::scalar(&c["kind"]).as_str()){
  let enabled:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_billing_plan p JOIN pan_file_groups g ON g.group_id=p.group_id WHERE p.plan_id=? AND p.enabled=1 AND g.enabled=1").bind(db::num(&c["planId"])).fetch_one(&mut *tx).await?;if enabled!=1{return Err(bad("兑换套餐或用户组已停用"))}
 }
 let id=auth::random_hex(16);let claim_hash=auth::token_hash(claim);let req=format!("redeem_{}_{}",db::num(&c["codeId"]),&claim_hash[..16]);
 insert_order(&mut tx,&id,a.id(),&req,&auth::token_hash(&format!("{code}:{claim}")),&db::scalar(&c["kind"]),&snap,db::num(&c["cycles"]),db::num(&c["amountCents"]),"redeem").await?;
 let order=one_tx(&mut tx,"SELECT * FROM pan_billing_order WHERE order_id=?",&[json!(id)]).await?;fulfill_locked(&mut tx,&order).await?;
 sqlx::query("INSERT INTO pan_redeem_use(code_id,user_id,order_id,claim_key) VALUES(?,?,?,?)").bind(db::num(&c["codeId"])).bind(a.id()).bind(&id).bind(claim).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_redeem_code SET used_count=used_count+1 WHERE code_id=?").bind(db::num(&c["codeId"])).execute(&mut *tx).await?;tx.commit().await?;order_view(app,&id,Some(a.id())).await
}
async fn save_plan(app:&App,a:&Actor,v:&Value)->Result<Value>{
 let id=v["planId"].as_i64().unwrap_or(0);let name=text(v,"name",80)?;let desc=db::scalar(&v["description"]);if desc.chars().count()>1000{return Err(bad("套餐说明过长"))}
 let gid=amount(v,"groupId",1,i64::MAX)?;let price=amount(v,"priceCents",0,100_000_000)?;let period=text(v,"periodUnit",16)?;
 if !["day","month","year","permanent"].contains(&period.as_str()){return Err(bad("周期单位无效"))}
 let count=amount(v,"periodCount",1,365)?;let upload=v["uploadSize"].as_i64().unwrap_or(0);let storage=v["storageBytes"].as_i64().unwrap_or(0);
 if upload<0||upload>8*1024*1024*1024||storage<0||storage>1024_i64.pow(5){return Err(bad("套餐额度无效"))}
 let exists:Option<i64>=sqlx::query_scalar("SELECT group_id FROM pan_file_groups WHERE group_id=? AND group_id<>2").bind(gid).fetch_optional(&app.pool).await?;if exists.is_none(){return Err(bad("请选择有效注册用户组"))}
 let values=[json!(name),json!(desc),json!(gid),json!(price),json!(period),json!(count),json!(flag(v,"stackable",true)),json!(flag(v,"isPaid",price>0)),json!(upload),json!(storage),json!(flag(v,"enabled",true)),json!(v["sortOrder"].as_i64().unwrap_or(0)),json!(a.id())];
 if id>0{let mut args=values.to_vec();args.push(json!(id));let n=db::query("UPDATE pan_billing_plan SET name=?,description=?,group_id=?,price_cents=?,period_unit=?,period_count=?,stackable=?,is_paid=?,upload_size=?,storage_bytes=?,enabled=?,sort_order=?,updated_by=? WHERE plan_id=?",&args).execute(&app.pool).await?.rows_affected();if n==0{return Err(AppError::missing())}Ok(json!({"planId":id}))}
 else{let n=db::query("INSERT INTO pan_billing_plan(name,description,group_id,price_cents,period_unit,period_count,stackable,is_paid,upload_size,storage_bytes,enabled,sort_order,updated_by) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",&values).execute(&app.pool).await?;Ok(json!({"planId":n.last_insert_id()}))}
}
async fn save_group(app:&App,a:&Actor,v:&Value)->Result<Value>{
 let id=amount(v,"groupId",1,i64::MAX)?;let name=text(v,"name",80)?;let pool=db::scalar(&v["storagePool"]);let pool=if pool.is_empty(){"free_local"}else{&pool};
 let valid:Option<i64>=sqlx::query_scalar("SELECT CAST(COUNT(*) AS SIGNED) FROM pan_storage_pool WHERE pool_key=? AND enabled=1 AND read_only=0").bind(pool).fetch_optional(&app.pool).await?;if valid!=Some(1){return Err(bad("请选择启用且可写的存储池"))}
 let maxfile=amount(v,"maxFileBytes",0,8*1024*1024*1024)?;let maxstorage=amount(v,"maxStorageBytes",0,1024_i64.pow(5))?;let active=amount(v,"maxActiveUploads",1,64)?;let over=amount(v,"overageCentsPerGib",0,1_000_000)?;
 if id==2&&(pool!="free_local"||over!=0||flag(v,"allowApi",false)!=0){return Err(bad("匿名组不能使用付费池、余额或 API"))}
 let mut tx=app.pool.begin().await?;
 sqlx::query("INSERT INTO pan_file_groups(group_id,name,enabled,allow_upload,allow_delete,allow_preview,allow_api,max_file_bytes,max_storage_bytes,max_active_uploads,storage_pool,overage_cents_per_gib) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE name=VALUES(name),enabled=VALUES(enabled),allow_upload=VALUES(allow_upload),allow_delete=VALUES(allow_delete),allow_preview=VALUES(allow_preview),allow_api=VALUES(allow_api),max_file_bytes=VALUES(max_file_bytes),max_storage_bytes=VALUES(max_storage_bytes),max_active_uploads=VALUES(max_active_uploads),storage_pool=VALUES(storage_pool),overage_cents_per_gib=VALUES(overage_cents_per_gib)")
 .bind(id).bind(name).bind(flag(v,"enabled",true)).bind(flag(v,"allowUpload",true)).bind(flag(v,"allowDelete",true)).bind(flag(v,"allowPreview",true)).bind(flag(v,"allowApi",id!=2)).bind(maxfile).bind(maxstorage).bind(active).bind(pool).bind(over).execute(&mut *tx).await?;
 event(&mut tx,a.id(),None,&format!("group:{}",auth::random_hex(16)),"group_config",Some(a.id()),v.clone()).await?;tx.commit().await?;Ok(json!({"groupId":id}))
}
async fn adjust_wallet(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let uid=amount(&i.body,"userId",1,i64::MAX)?;let delta=amount(&i.body,"deltaCents",-1_000_000,1_000_000)?;if delta==0{return Err(bad("调整金额不能为零"))}let note=text(&i.body,"note",200)?;let request=i.s("requestKey");key(&request)?;
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,uid).await?;
 let balance=wallet_entry(&mut tx,uid,delta,&format!("adjust:{}:{request}",a.id()),"admin_adjust",&request,Some(a.id()),&note).await?;
 tx.commit().await?;Ok(json!({"userId":uid,"balanceCents":balance}))
}
async fn maintain_member(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let uid=amount(&i.body,"userId",1,i64::MAX)?;if i.s("action")=="cancel"{cancel(app,uid,a.id()).await?;return Ok(json!({"cancelled":true}))}
 let request=i.s("requestKey");key(&request)?;let cycles=amount(&i.body,"cycles",1,24)?;let note=i.s("note").trim().to_string();if note.chars().count()>200||note.chars().any(char::is_control){return Err(bad("操作备注不能超过 200 字或包含控制字符"))}let note=if note.is_empty(){"管理员操作".to_string()}else{note};
 let mut tx=app.pool.begin().await?;lock_user(&mut tx,uid).await?;
 let req=format!("admin_{request}");let hash=auth::token_hash(&json!({"planId":i.body["planId"],"cycles":cycles,"note":note}).to_string());
 let old=one_tx(&mut tx,"SELECT * FROM pan_billing_order WHERE user_id=? AND request_key=? FOR UPDATE",&[json!(uid),json!(req)]).await?;
 if !old.is_null(){if old["requestHash"]!=hash{return Err(bad("维护请求标识冲突"))}tx.commit().await?;return order_view(app,&db::scalar(&old["orderId"]),None).await}
 let mut plan=one_tx(&mut tx,"SELECT * FROM pan_billing_plan WHERE plan_id=?",&[i.body["planId"].clone()]).await?;if plan.is_null(){return Err(AppError::missing())}plan["maintenanceNote"]=json!(note);plan["actorUserId"]=json!(a.id());
 if plan["periodUnit"]=="permanent"&&cycles!=1{return Err(bad("永久套餐只能授予一次"))}
 let id=auth::random_hex(16);insert_order(&mut tx,&id,uid,&req,&hash,"plan",&plan,cycles,0,"admin").await?;let order=one_tx(&mut tx,"SELECT * FROM pan_billing_order WHERE order_id=?",&[json!(id)]).await?;fulfill_locked(&mut tx,&order).await?;tx.commit().await?;order_view(app,&id,None).await
}
fn optional_date(v:&Value)->Result<Option<NaiveDateTime>>{
 if v.is_null()||v.as_str().is_some_and(str::is_empty){return Ok(None)}let text=v.as_str().ok_or_else(||bad("时间格式无效"))?;
 let date=chrono::DateTime::parse_from_rfc3339(text).map(|v|v.naive_utc()).or_else(|_|NaiveDateTime::parse_from_str(text,"%Y-%m-%d %H:%M:%S")).map_err(|_|bad("时间请使用带时区ISO格式或UTC年月日时分秒"))?;
 Ok(Some(date.with_nanosecond(0).unwrap()))
}
fn code_window(v:&Value,old:Option<&Value>)->Result<(Option<NaiveDateTime>,Option<NaiveDateTime>)>{
 let starts=if v.get("startsAt").is_some(){optional_date(&v["startsAt"])?}else{old.map(|o|optional_date(&o["startsAt"])).transpose()?.flatten()};
 let expires=if v.get("expiresAt").is_some(){optional_date(&v["expiresAt"])?}else if v.get("expiresDays").is_some(){let days=amount(v,"expiresDays",0,3650)?;if days==0{None}else{Some(Utc::now().naive_utc().with_nanosecond(0).unwrap()+ChronoDuration::days(days))}}else if let Some(old)=old{optional_date(&old["expiresAt"])?}else{Some(Utc::now().naive_utc().with_nanosecond(0).unwrap()+ChronoDuration::days(30))};
 if starts.zip(expires).is_some_and(|(s,e)|s>=e){return Err(bad("兑换结束时间必须晚于开始时间"))}Ok((starts,expires))
}
async fn create_codes(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let kind=i.s("kind");let count=amount(&i.body,"count",1,100)?;let uses=amount(&i.body,"maxUses",0,10000)?;let per=i.body["perUserLimit"].as_i64().unwrap_or(1);if !(0..=10000).contains(&per){return Err(bad("每人次数须为0至10000，0为不限"))}
 let cycles=i.body["cycles"].as_i64().unwrap_or(1);if !(1..=24).contains(&cycles){return Err(bad("周期数量必须为 1–24"))}
 let custom=if i.s("code").trim().is_empty(){None}else{if count!=1{return Err(bad("自定义兑换码只能生成一个"))}Some(normalized_code(&i.s("code"))?)};let(starts,expires)=code_window(&i.body,None)?;
 let (mut snapshot,cents)=match kind.as_str(){"recharge"=>(json!({"name":"余额兑换"}),amount(&i.body,"amountCents",1,1_000_000)?),"plan"|"bundle"=>{
  let row=db::one(&app.pool,"SELECT p.* FROM pan_billing_plan p JOIN pan_file_groups g ON g.group_id=p.group_id WHERE p.plan_id=? AND p.enabled=1 AND g.enabled=1",&[i.body["planId"].clone()]).await?;if row.is_null(){return Err(bad("套餐不存在或已停用"))}if row["periodUnit"]=="permanent"&&cycles!=1{return Err(bad("永久套餐只能兑换一次"))}(row,if kind=="bundle"{amount(&i.body,"amountCents",1,1_000_000)?}else{0})},_=>return Err(bad("兑换类型无效"))};
 if kind=="bundle"{snapshot["redeemBalanceCents"]=json!(cents)}if let Some(stack)=i.body["stackable"].as_bool(){snapshot["stackable"]=json!(i64::from(stack))}
 let mut tx=app.pool.begin().await?;let mut codes=vec![];for _ in 0..count{let code=custom.clone().unwrap_or_else(||auth::random_hex(16).to_ascii_uppercase());let hint=if code.len()>8{format!("{}…{}",&code[..4],&code[code.len()-4..])}else{"自定义短码".into()};
 let result=sqlx::query("INSERT INTO pan_redeem_code(code_hash,code_hint,kind,amount_cents,plan_id,cycles,snapshot_json,max_uses,per_user_limit,starts_at,expires_at,created_by) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
 .bind(auth::token_hash(&code)).bind(&hint).bind(&kind).bind(cents).bind(snapshot["planId"].as_i64()).bind(cycles).bind(snapshot.to_string()).bind(uses).bind(per).bind(starts).bind(expires).bind(a.id()).execute(&mut *tx).await?;codes.push(json!({"codeId":result.last_insert_id(),"code":code}));}
 event(&mut tx,a.id(),None,&format!("codes:{}",auth::random_hex(16)),"redeem_created",Some(a.id()),json!({"count":count,"kind":kind,"amountCents":cents,"planId":snapshot["planId"],"maxUses":uses,"perUserLimit":per,"startsAt":starts,"expiresAt":expires})).await?;tx.commit().await?;Ok(json!({"codes":codes,"displayOnce":true}))
}
async fn update_code(app:&App,a:&Actor,i:&Input)->Result<()>{
 let id=amount(&i.body,"codeId",1,i64::MAX)?;let mut tx=app.pool.begin().await?;let old=one_tx(&mut tx,"SELECT * FROM pan_redeem_code WHERE code_id=? FOR UPDATE",&[json!(id)]).await?;if old.is_null(){return Err(AppError::missing())}
 let(starts,expires)=code_window(&i.body,Some(&old))?;let maximum=if i.body.get("maxUses").is_some(){amount(&i.body,"maxUses",0,10000)?}else{db::num(&old["maxUses"])};let per=if i.body.get("perUserLimit").is_some(){amount(&i.body,"perUserLimit",0,10000)?}else{db::num(&old["perUserLimit"])};
 if maximum>0&&maximum<db::num(&old["usedCount"]){return Err(bad("总次数不能低于已核销次数"))}let enabled=i.body["enabled"].as_bool().map(i8::from).unwrap_or(db::num(&old["enabled"]) as i8);
 sqlx::query("UPDATE pan_redeem_code SET enabled=?,max_uses=?,per_user_limit=?,starts_at=?,expires_at=? WHERE code_id=?").bind(enabled).bind(maximum).bind(per).bind(starts).bind(expires).bind(id).execute(&mut *tx).await?;
 event(&mut tx,a.id(),None,&format!("codeupdate:{}",auth::random_hex(16)),"redeem_rules",Some(a.id()),json!({"codeId":id,"enabled":enabled,"maxUses":maximum,"perUserLimit":per,"startsAt":starts,"expiresAt":expires})).await?;tx.commit().await?;Ok(())
}
async fn page(app:&App,i:&Input,select:&str,where_sql:&str,args:Vec<Value>,order:&str)->Result<Value>{
 let size=i.s("pageSize").parse::<i64>().unwrap_or(20).clamp(1,100);let page=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,1_000_000);
 let count=db::one(&app.pool,&format!("SELECT COUNT(*) AS total {where_sql}"),&args).await?;let mut params=args;params.push(json!(size));params.push(json!((page-1)*size));
 let rows=db::rows(&app.pool,&format!("SELECT {select} {where_sql} ORDER BY {order} LIMIT ? OFFSET ?"),&params).await?;Ok(json!({"code":200,"rows":rows,"total":count["total"]}))
}
fn renewal_reminder_at(member:&Value,now:NaiveDateTime,moving:i64)->Value{
 let Some(expires)=member["expiresAt"].as_str().and_then(|value|NaiveDateTime::parse_from_str(value,"%Y-%m-%d %H:%M:%S").ok())else{return Value::Null};let seconds=(expires-now).num_seconds();
 if member["effectiveStatus"]=="expired"||seconds<=0{json!({"stage":if moving>0{"moving"}else{"expired"},"level":"error","title":"会员已到期","message":if moving>0{format!("会员权益已结束，{moving} 个文件正在切换为普通文件；续费可继续享受高速文件服务。") }else{"会员权益已结束，文件使用普通存储服务；续费可享受高速文件服务。".into()},"expiresAt":expires.format("%Y-%m-%d %H:%M:%S").to_string(),"daysRemaining":0})}
 else if seconds<=3*86400{json!({"stage":"three_days","level":"error","title":"会员将在3天内到期","message":"请尽快续费。到期后文件将切换为普通文件。","expiresAt":expires.format("%Y-%m-%d %H:%M:%S").to_string(),"daysRemaining":((seconds+86399)/86400)})}
 else if seconds<=7*86400{json!({"stage":"seven_days","level":"warning","title":"会员将在7天内到期","message":"建议提前续费；到期后文件将切换为普通文件。","expiresAt":expires.format("%Y-%m-%d %H:%M:%S").to_string(),"daysRemaining":((seconds+86399)/86400)})}
 else{Value::Null}
}
pub async fn handle(app:&App,a:&Actor,i:&Input)->Result<Option<Response>>{
 let manage=i.path.starts_with("pan/manage/billing/");if !manage&&!i.path.starts_with("pan/billing/"){return Ok(None)}
 if a.api_credential{return Err(AppError::forbidden())}a.require(if manage{"pan:billing:manage"}else{"pan:billing:list"})?;
 if i.method.as_str()!="GET"{app.gates.lock().unwrap().rate(format!("billing:{}",a.id()),120)?;}
 let p=i.path.trim_start_matches(if manage{"pan/manage/billing/"}else{"pan/billing/"});
 let result=match(i.method.as_str(),p,manage){
  ("GET","summary",false)=>{let e=effective(app,a.id()).await?;let wallet=db::one(&app.pool,"SELECT balance_cents FROM pan_wallet WHERE user_id=?",&[json!(a.id())]).await?;let member=db::one(&app.pool,"SELECT m.*,p.name AS plan_name,CASE WHEN m.status='active' AND (m.expires_at IS NULL OR m.expires_at>NOW()) THEN 'active' WHEN m.status='active' THEN 'expired' ELSE m.status END AS effective_status FROM pan_membership m LEFT JOIN pan_billing_plan p ON p.plan_id=m.plan_id WHERE m.user_id=?",&[json!(a.id())]).await?;let moving:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_file_migration WHERE user_id=? AND target_pool='free_local' AND status IN('pending','processing','failed')").bind(a.id()).fetch_one(&app.pool).await?;let reminder=renewal_reminder_at(&member,Utc::now().naive_utc(),moving);data(json!({"effective":e,"balanceCents":db::num(&wallet["balanceCents"]),"membership":member,"renewalReminder":reminder,"payTypes":methods(app).await?}))},
  ("GET","plans",false)=>data(json!(db::rows(&app.pool,"SELECT p.*,g.name AS group_name,g.allow_upload,g.allow_delete,g.allow_preview,g.allow_api,g.max_file_bytes,g.max_storage_bytes,g.max_active_uploads,g.storage_pool,g.overage_cents_per_gib FROM pan_billing_plan p JOIN pan_file_groups g ON g.group_id=p.group_id WHERE p.enabled=1 AND g.enabled=1 ORDER BY p.sort_order,p.plan_id",&[]).await?)),
  ("GET","extension/quote",false)=>{let request=extension_query(i)?;let mut tx=app.pool.begin().await?;let quote=extension_quote_in_tx(&mut tx,a.id(),&request).await?;tx.commit().await?;data(quote)},
  ("POST","orders",false)=>{a.require("pan:billing:buy")?;data(checkout(app,a,i).await?)},
  ("POST","redeem",false)=>{a.require("pan:billing:buy")?;app.gates.lock().unwrap().rate(format!("redeem:{}",a.id()),20)?;data(redeem(app,a,i).await?)},
  ("POST","membership/cancel",false)=>{a.require("pan:billing:buy")?;cancel(app,a.id(),a.id()).await?;crate::ok()},
  ("GET","orders",_)=>page(app,i,"order_id,user_id,kind,plan_id,cycles,amount_cents,pay_type,status,paid_at,fulfilled_at,last_error,created_at","FROM pan_billing_order WHERE (? IS NULL OR user_id=?)",vec![json!(if manage{None}else{Some(a.id())}),json!(if manage{None}else{Some(a.id())})],"created_at DESC,order_id DESC").await?,
  ("GET","ledger",_)=>page(app,i,"ledger_id,user_id,delta_cents,balance_after,kind,source_ref,actor_user_id,note,created_at","FROM pan_wallet_ledger WHERE (? IS NULL OR user_id=?)",vec![json!(if manage{None}else{Some(a.id())}),json!(if manage{None}else{Some(a.id())})],"ledger_id DESC").await?,
  ("GET",path,_) if path.starts_with("orders/")=>data(order_view(app,path.trim_start_matches("orders/"),if manage{None}else{Some(a.id())}).await?),
  ("POST",path,_) if path.starts_with("orders/")&&path.ends_with("/query")=>{a.require(if manage{"pan:billing:reconcile"}else{"pan:billing:buy"})?;app.gates.lock().unwrap().rate(format!("payment-query:{}",a.id()),30)?;data(query_order(app,a,path.trim_start_matches("orders/").trim_end_matches("/query"),manage).await?)},
  ("GET","plans",true)=>data(json!(db::rows(&app.pool,"SELECT p.*,g.max_storage_bytes,g.name AS group_name FROM pan_billing_plan p JOIN pan_file_groups g ON g.group_id=p.group_id ORDER BY p.sort_order,p.plan_id",&[]).await?)),
  ("PUT","plans",true)=>{a.require("pan:billing:configure")?;data(save_plan(app,a,&i.body).await?)},
  ("GET","groups",true)=>data(json!(db::rows(&app.pool,"SELECT * FROM pan_file_groups ORDER BY group_id",&[]).await?)),
  ("PUT","groups",true)=>{a.require("pan:billing:configure")?;data(save_group(app,a,&i.body).await?)},
  ("POST","wallet/adjust",true)=>{a.require("pan:billing:adjust")?;data(adjust_wallet(app,a,i).await?)},
  ("PUT","memberships",true)=>{a.require("pan:billing:adjust")?;data(maintain_member(app,a,i).await?)},
  ("GET","memberships",true)=>page(app,i,"m.*,p.name AS plan_name,CASE WHEN m.status='active' AND (m.expires_at IS NULL OR m.expires_at>NOW()) THEN 'active' WHEN m.status='active' THEN 'expired' ELSE m.status END AS effective_status","FROM pan_membership m LEFT JOIN pan_billing_plan p ON p.plan_id=m.plan_id",vec![],"m.updated_at DESC,m.user_id DESC").await?,
  ("GET","events",true)=>page(app,i,"*","FROM pan_billing_event",vec![],"event_id DESC").await?,
  ("GET","codes",true)=>page(app,i,"code_id,code_hint,kind,amount_cents,plan_id,cycles,max_uses,used_count,per_user_limit,enabled,starts_at,expires_at,created_by,created_at","FROM pan_redeem_code",vec![],"code_id DESC").await?,
  ("POST","codes",true)=>{a.require("pan:billing:redeem")?;data(create_codes(app,a,i).await?)},
  ("PUT","codes",true)=>{a.require("pan:billing:redeem")?;update_code(app,a,i).await?;crate::ok()},
  ("POST","replay",true)=>{a.require("pan:billing:reconcile")?;data(json!({"fulfilled":replay_once(app).await?}))},
  _=>return Err(AppError::missing()),
 };Ok(Some(Json(result).into_response()))
}
#[cfg(test)]mod tests{use super::*;
 fn e()->Effective{Effective{group_id:3,name:"test".into(),enabled:1,allow_upload:1,allow_delete:1,allow_preview:1,allow_api:1,max_file_bytes:0,max_storage_bytes:1024*1024*1024,max_active_uploads:8,storage_pool:"paid_local".into(),overage_cents_per_gib:50,paid:true}}
 #[test]fn overage_only_new_bytes(){let e=e();assert_eq!(quote_overage(&e,0,1024*1024*1024).unwrap(),0);assert_eq!(quote_overage(&e,2*1024*1024*1024,1024*1024*1024).unwrap(),50);assert_eq!(quote_overage(&e,512*1024*1024,1024*1024*1024).unwrap(),25);let mut free=e;free.paid=false;assert!(quote_overage(&free,1024*1024*1024,1).is_err());}
 #[test]fn calendar_month_and_permanent(){let t=NaiveDateTime::parse_from_str("2026-01-31 12:00:00","%Y-%m-%d %H:%M:%S").unwrap();assert_eq!(end_time(t,"month",1).unwrap().unwrap().to_string(),"2026-02-28 12:00:00");assert!(end_time(t,"permanent",1).unwrap().is_none());assert!(end_time(t,"invalid",1).is_err());}
 #[test]fn custom_extension_prices_space_and_time_independently(){assert_eq!(extension_cost(60*GIB,3,10,0).unwrap(),(10*GIB,600,0,600));assert_eq!(extension_cost(60*GIB,3,0,2).unwrap(),(0,0,2400,2400));assert_eq!(extension_cost(60*GIB,3,10,2).unwrap(),(10*GIB,600,2800,3400));assert!(extension_inputs(&json!({"storageGib":5,"months":0})).is_err());assert!(extension_inputs(&json!({"storageGib":0,"months":0})).is_err());}
 #[test]fn extension_remaining_term_uses_calendar_months(){let now=NaiveDateTime::parse_from_str("2026-08-09 12:00:00","%Y-%m-%d %H:%M:%S").unwrap();let one=NaiveDateTime::parse_from_str("2026-09-09 12:00:00","%Y-%m-%d %H:%M:%S").unwrap();let year=NaiveDateTime::parse_from_str("2027-08-09 12:00:00","%Y-%m-%d %H:%M:%S").unwrap();assert_eq!(remaining_billing_months(now,one).unwrap(),1);assert_eq!(remaining_billing_months(now,year).unwrap(),12);}
 #[test]fn aliases_and_money(){assert_eq!(pay_type("wechat").unwrap(),"wxpay");assert!(pay_type("balance").is_err());assert!(amount(&json!({"n":1.2}),"n",1,100).is_err());assert!(key("short").is_err());}
 #[test]fn membership_reminders_use_seven_three_and_expired_stages(){let now=NaiveDateTime::parse_from_str("2026-09-10 12:00:00","%Y-%m-%d %H:%M:%S").unwrap();let member=|expiry:&str,status:&str|json!({"expiresAt":expiry,"effectiveStatus":status});assert_eq!(renewal_reminder_at(&member("2026-09-17 11:00:00","active"),now,0)["stage"],"seven_days");assert_eq!(renewal_reminder_at(&member("2026-09-13 11:00:00","active"),now,0)["stage"],"three_days");assert_eq!(renewal_reminder_at(&member("2026-09-10 11:00:00","expired"),now,2)["stage"],"moving");assert!(renewal_reminder_at(&member("2026-09-18 12:00:00","active"),now,0).is_null());}
}
