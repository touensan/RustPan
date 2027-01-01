//! Paid resource grants are independent of visibility, extraction passwords and moderation.
use crate::{App,AppError,Input,Result,auth::{self,Actor},data,db,pan_files::FileAccess};
use axum::{Json,http::{HeaderMap,HeaderValue,StatusCode,header},response::{IntoResponse,Response}};
use chrono::Utc;
use serde_json::{Value,json};
use sqlx::{MySql,Transaction};
use std::{collections::HashSet,time::Duration};
fn bad(s:&str)->AppError{AppError::bad(s)}
fn payment_required()->AppError{AppError(StatusCode::PAYMENT_REQUIRED,"请先购买下载授权".into())}
fn cookie(h:&HeaderMap,key:&str)->Option<String>{h.get(header::COOKIE)?.to_str().ok()?.split(';').find_map(|p|{let(k,v)=p.trim().split_once('=')?;(k==key&&v.len()==64&&v.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())).then(||v.to_owned())})}
pub fn guest_hash(h:&HeaderMap)->Option<String>{cookie(h,"pan_paid_guest").map(|s|auth::token_hash(&s))}
/// Office grants may carry this digest after full authorization, never a plaintext cookie.
pub fn browser_subject_hash(h:&HeaderMap)->Option<String>{cookie(h,"pan_paid_user").map(|s|auth::token_hash(&s)).or_else(||guest_hash(h))}
async fn native_user(app:&App,hash:&str)->Result<Option<i64>>{
 sqlx::query_scalar("SELECT s.user_id FROM pan_paid_session s JOIN sys_access_token t ON t.token_hash=s.session_hash AND t.user_id=s.user_id JOIN sys_user u ON u.user_id=s.user_id WHERE s.token_hash=? AND s.expires_at>NOW() AND t.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL").bind(hash).fetch_optional(&app.pool).await.map_err(Into::into)
}
async fn buyers(app:&App,h:&HeaderMap,a:Option<&Actor>)->Result<Vec<String>>{
 let mut out=Vec::new();if let Some(a)=a{out.push(format!("u:{}",a.id()))}else if let Some(v)=cookie(h,"pan_paid_user"){if let Some(uid)=native_user(app,&auth::token_hash(&v)).await?{out.push(format!("u:{uid}"));}}
 if let Some(g)=guest_hash(h){out.push(format!("g:{g}"));}Ok(out)
}
async fn grant_exists(app:&App,buyer:&str,kind:&str,r:&str,version:i64,owner:i64)->Result<bool>{let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_grant WHERE buyer_key=? AND resource_kind=? AND resource_ref=? AND resource_version=? AND owner_user_id=? AND status='active'").bind(buyer).bind(kind).bind(r).bind(version).bind(owner).fetch_one(&app.pool).await?;Ok(n>0)}
pub async fn file_access(app:&App,row:&FileAccess,h:&HeaderMap,a:Option<&Actor>)->Result<bool>{let Some(owner)=row.user_id else{return Ok(false)};for b in buyers(app,h,a).await?{if grant_exists(app,&b,"file",&row.file_id,0,owner).await?{return Ok(true)}}Ok(false)}
pub async fn file_access_for_guest_hash(app:&App,row:&FileAccess,hash:&str)->Result<bool>{
 if hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return Ok(false)}let Some(owner)=row.user_id else{return Ok(false)};
 let known:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_session WHERE token_hash=?").bind(hash).fetch_one(&app.pool).await?;
 if known>0{if let Some(uid)=native_user(app,hash).await?{return grant_exists(app,&format!("u:{uid}"),"file",&row.file_id,0,owner).await}return Ok(false)}
 grant_exists(app,&format!("g:{hash}"),"file",&row.file_id,0,owner).await
}
pub struct SharePurchaseContext{files:HashSet<String>}
impl SharePurchaseContext{pub fn covers(&self,file_id:&str)->bool{self.files.contains(file_id)}}
pub async fn ensure_share_download(app:&App,share_id:i64,version:i64,price_cents:i64,owner:i64,h:&HeaderMap,a:Option<&Actor>)->Result<SharePurchaseContext>{
 let current:Option<(i64,i64,String,Option<chrono::NaiveDateTime>,i64)>=sqlx::query_as("SELECT user_id,access_version,status,expires_at,price_cents FROM pan_shares WHERE share_id=? AND deleted_at IS NULL").bind(share_id).fetch_optional(&app.pool).await?;
 if !current.is_some_and(|(u,v,s,e,p)|u==owner&&v==version&&p==price_cents&&s=="active"&&e.is_none_or(|v|v>Utc::now().naive_utc())){return Err(AppError::forbidden())}
 if price_cents==0{return Ok(SharePurchaseContext{files:HashSet::new()})}
 // Ownership is already checked by the share/file policy; it does not become transferable.
 let own=a.is_some_and(|v|v.id()==owner||v.require("pan:manage:share:edit").is_ok());
 if own{let ids:Vec<String>=sqlx::query_scalar("SELECT file_id FROM pan_share_items WHERE share_id=?").bind(share_id).fetch_all(&app.pool).await?;return Ok(SharePurchaseContext{files:ids.into_iter().collect()})}
 for buyer in buyers(app,h,a).await?{
  let manifest:Option<String>=sqlx::query_scalar("SELECT manifest_json FROM pan_paid_grant WHERE buyer_key=? AND resource_kind='share' AND resource_ref=? AND resource_version=? AND owner_user_id=? AND status='active' ORDER BY created_at LIMIT 1").bind(&buyer).bind(share_id.to_string()).bind(version).bind(owner).fetch_optional(&app.pool).await?;
  if let Some(s)=manifest{let files:Vec<String>=serde_json::from_str(&s).map_err(|_|bad("分享购买快照无效"))?;return Ok(SharePurchaseContext{files:files.into_iter().collect()})}
 }Err(payment_required())
}
async fn actor(app:&App,i:&Input)->Result<Option<Actor>>{if i.headers.contains_key(header::AUTHORIZATION){Ok(Some(auth::actor(app,&i.headers).await?))}else{Ok(None)}}
fn set_cookie(app:&App,response:&mut Response,key:&str,value:&str,seconds:i64)->Result<()>{let s=format!("{key}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{}",if app.url.starts_with("https://"){"; Secure"}else{""});response.headers_mut().append(header::SET_COOKIE,HeaderValue::from_str(&s).map_err(|_|bad("授权Cookie格式无效"))?);Ok(())}
async fn session_cookie(app:&App,i:&Input,a:&Actor,response:&mut Response)->Result<()>{
 let session=auth::token_hash(&auth::bearer(&i.headers));if let Some(current)=cookie(&i.headers,"pan_paid_user"){
  let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_session WHERE token_hash=? AND session_hash=? AND user_id=? AND expires_at>NOW()").bind(auth::token_hash(&current)).bind(&session).bind(a.id()).fetch_one(&app.pool).await?;if n==1{return Ok(())}
 }
 app.gates.lock().unwrap().rate(format!("paid-cookie:{}",a.id()),30)?;
 let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_session WHERE user_id=? AND expires_at>NOW()").bind(a.id()).fetch_one(&app.pool).await?;if active>=100{return Err(bad("当前浏览器授权过多，请使用已有浏览器授权或稍后重试"))}
 let token=auth::random_hex(32);sqlx::query("DELETE FROM pan_paid_session WHERE expires_at<NOW() LIMIT 500").execute(&app.pool).await?;
 sqlx::query("INSERT INTO pan_paid_session(token_hash,user_id,session_hash,expires_at) SELECT ?,?,?,LEAST(expires_at,DATE_ADD(NOW(),INTERVAL 24 HOUR)) FROM sys_access_token WHERE token_hash=? AND user_id=? AND expires_at>NOW()")
 .bind(auth::token_hash(&token)).bind(a.id()).bind(&session).bind(&session).bind(a.id()).execute(&app.pool).await?;set_cookie(app,response,"pan_paid_user",&token,86400)
}
async fn one_tx(tx:&mut Transaction<'_,MySql>,sql:&str,args:&[Value])->Result<Value>{db::query(sql,args).fetch_optional(&mut **tx).await?.map(db::row).transpose().map(|v|v.unwrap_or(Value::Null))}
async fn config(app:&App)->Result<Value>{db::one(&app.pool,"SELECT * FROM pan_paid_config WHERE config_id=1",&[]).await}
fn split(cents:i64,platform:i64,referral:i64,has_referrer:bool)->Result<(i64,i64,i64)>{if cents<1||!(0..=10000).contains(&platform)||referral<0||referral>platform{return Err(bad("分账比例无效"))}let fee=(cents as i128*platform as i128/10000) as i64;let promoted=if has_referrer{(cents as i128*referral as i128/10000) as i64}else{0};Ok((cents-fee,promoted,fee-promoted))}
#[derive(Clone)]struct Resource{kind:String,reference:String,version:i64,owner:i64,name:String,price:i64,files:Vec<String>,url:String}
async fn resource(app:&App,kind:&str,r:&str)->Result<Resource>{let mut tx=app.pool.begin().await?;let out=resource_tx(&mut tx,kind,r,false).await?;tx.commit().await?;Ok(out)}
async fn resource_tx(tx:&mut Transaction<'_,MySql>,kind:&str,r:&str,lock:bool)->Result<Resource>{
 if r.is_empty()||r.len()>64||!r.bytes().all(|v|v.is_ascii_alphanumeric()){return Err(AppError::missing())}let suffix=if lock{" FOR UPDATE"}else{""};
 if kind=="file"{
  let f=one_tx(tx,&format!("SELECT f.file_id,f.name,f.user_id,f.visibility,f.security_status,f.deleted_at,a.price_cents FROM pan_files f LEFT JOIN pan_file_access a ON a.file_id=f.file_id WHERE f.file_id=?{suffix}"),&[json!(r)]).await?;
  if f.is_null()||f["userId"].is_null()||!f["deletedAt"].is_null()||!["public","hidden"].contains(&db::scalar(&f["visibility"]).as_str())||!["normal","approved"].contains(&db::scalar(&f["securityStatus"]).as_str()){return Err(AppError::missing())}
  Ok(Resource{kind:kind.into(),reference:r.into(),version:0,owner:db::num(&f["userId"]),name:db::scalar(&f["name"]),price:db::num(&f["priceCents"]),files:vec![r.into()],url:format!("/f/{r}")})
 }else if kind=="share"{
  let s=one_tx(tx,&format!("SELECT * FROM pan_shares WHERE code=? AND deleted_at IS NULL AND status='active' AND (expires_at IS NULL OR expires_at>NOW()){suffix}"),&[json!(r)]).await?;if s.is_null(){return Err(AppError::missing())}
  let id=db::num(&s["shareId"]);let files:Vec<String>=sqlx::query_scalar("SELECT i.file_id FROM pan_share_items i JOIN pan_files f ON f.file_id=i.file_id WHERE i.share_id=? AND f.user_id=? AND f.deleted_at IS NULL AND f.visibility IN('public','hidden') AND f.security_status IN('normal','approved') ORDER BY i.position").bind(id).bind(db::num(&s["userId"])).fetch_all(&mut **tx).await?;
  let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_share_items WHERE share_id=?").bind(id).fetch_one(&mut **tx).await?;if files.is_empty()||files.len() as i64!=count{return Err(bad("分享含不可访问的文件，请联系分享者"))}
  Ok(Resource{kind:kind.into(),reference:id.to_string(),version:db::num(&s["accessVersion"]),owner:db::num(&s["userId"]),name:db::scalar(&s["title"]),price:db::num(&s["priceCents"]),files,url:format!("/s/{r}")})
 }else{Err(bad("资源类型无效"))}
}
async fn methods(app:&App)->Result<Value>{
 let cfg=crate::extra::settings(app,"payment",false).await?;let mut out=vec![json!("wallet")];
 if cfg["enabled"]==true{for value in cfg["enabledPayTypes"].as_array().cloned().unwrap_or_default(){if value!="wallet"&&!out.contains(&value){out.push(value)}}}
 Ok(json!(out))
}
async fn quote(app:&App,i:&Input,a:Option<&Actor>)->Result<Value>{let r=resource(app,&i.s("kind"),&i.s("ref")).await?;let owner=a.is_some_and(|v|v.id()==r.owner);let mut purchased=r.price==0||owner;for b in buyers(app,&i.headers,a).await?{purchased|=grant_exists(app,&b,&r.kind,&r.reference,r.version,r.owner).await?;}
 Ok(json!({"kind":r.kind,"ref":i.s("ref"),"name":crate::pan_moderation::mask_public_text(&r.name),"priceCents":r.price,"purchased":purchased,"payTypes":methods(app).await?,"owner":owner,"resourceUrl":r.url,"loginRequiredForWallet":true,"sellingEnabled":db::num(&config(app).await?["enabled"])==1}))}
async fn referrer(tx:&mut Transaction<'_,MySql>,buyer:Option<i64>,code:&str,owner:i64)->Result<Option<i64>>{
 let uid=if let Some(b)=buyer{sqlx::query_scalar("SELECT referrer_user_id FROM pan_referral_link WHERE user_id=?").bind(b).fetch_optional(&mut **tx).await?}else if code.len()==32&&code.bytes().all(|b|b.is_ascii_hexdigit()){
  sqlx::query_scalar("SELECT user_id FROM pan_referral_profile WHERE code=?").bind(code).fetch_optional(&mut **tx).await?
 }else{None};
 let Some(uid)=uid.filter(|u|Some(*u)!=buyer&&*u!=owner) else{return Ok(None)};
 let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user WHERE user_id=? AND status='0' AND delete_time IS NULL").bind(uid).fetch_one(&mut **tx).await?;Ok((exists==1).then_some(uid))
}
fn valid_request(s:&str)->Result<()>{if !(16..=64).contains(&s.len())||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){return Err(bad("请求标识必须为16–64位字母或数字"))}Ok(())}
fn pay_type(s:&str)->Result<String>{Ok(match s.to_lowercase().as_str(){"alipay"|"ali"=>"alipay","wxpay"|"wx"|"wechat"=>"wxpay","qqpay"|"qq"=>"qqpay","wallet"=>"wallet",_=>return Err(bad("支付方式无效"))}.into())}
async fn order(app:&App,id:&str)->Result<Value>{if id.len()!=32||!id.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return Err(AppError::missing())}let row=db::one(&app.pool,"SELECT o.*,p.status AS gateway_status,p.pay_info,g.status AS grant_status FROM pan_paid_order o LEFT JOIN sys_payment_order p ON p.out_trade_no=o.gateway_order LEFT JOIN pan_paid_grant g ON g.order_id=o.order_id WHERE o.order_id=?",&[json!(id)]).await?;if row.is_null(){return Err(AppError::missing())}Ok(row)}
fn view(o:&Value)->Result<Value>{let s:Value=serde_json::from_str(&db::scalar(&o["snapshotJson"])).map_err(|_|bad("订单快照无效"))?;
 Ok(json!({"orderId":o["orderId"],"kind":o["resourceKind"],"ref":s["ref"],"name":s["name"],"amountCents":o["amountCents"],"payType":o["payType"],"status":o["status"],"gatewayStatus":o["gatewayStatus"],"payInfo":o["payInfo"],"resourceUrl":s["resourceUrl"],"createdAt":o["createdAt"],"fulfilledAt":o["fulfilledAt"],"lastError":o["lastError"],"grantActive":o["grantStatus"]=="active"}))
}
async fn owns_order(app:&App,i:&Input,a:Option<&Actor>,id:&str)->Result<Value>{let o=order(app,id).await?;let buyer=db::scalar(&o["buyerKey"]);if !buyers(app,&i.headers,a).await?.contains(&buyer){return Err(AppError::missing())}Ok(o)}
async fn checkout(app:&App,i:&Input,a:Option<&Actor>)->Result<Value>{
 let uid=a.map(Actor::id);if let Some(a)=a{a.require("pan:paid:buy")?;crate::pan_accounts::require_bound_email(app,a).await?;}
 let buyer=if let Some(uid)=uid{format!("u:{uid}")}else{format!("g:{}",guest_hash(&i.headers).ok_or_else(||bad("请先刷新购买报价以建立浏览器授权"))?)};
 let request=i.s("requestKey");valid_request(&request)?;let pay=pay_type(&i.s("payType"))?;if pay=="wallet"&&uid.is_none(){return Err(bad("请登录后使用余额"))}
 let hash=auth::token_hash(&json!({"kind":i.s("kind"),"ref":i.s("ref"),"payType":pay}).to_string());
 let mut tx=app.pool.begin().await?;
 let cfg=one_tx(&mut tx,"SELECT * FROM pan_paid_config WHERE config_id=1 LOCK IN SHARE MODE",&[]).await?;if db::num(&cfg["enabled"])!=1{return Err(bad("付费购买暂未开放"))}
 let r=resource_tx(&mut tx,&i.s("kind"),&i.s("ref"),true).await?;if r.price==0{return Err(bad("此资源无需购买"))}if let Some(max)=i.body["maxAmountCents"].as_i64(){if max<r.price{return Err(bad("价格已变化并超过确认金额，请重新查看报价"))}}if uid==Some(r.owner){return Err(bad("不能购买自己的资源"))}
 let previous=one_tx(&mut tx,"SELECT * FROM pan_paid_order WHERE buyer_key=? AND request_key=? FOR UPDATE",&[json!(buyer),json!(request)]).await?;
 if !previous.is_null(){if previous["requestHash"]!=hash{return Err(bad("请求标识与原订单不一致"))}let id=db::scalar(&previous["orderId"]);tx.commit().await?;return view(&order(app,&id).await?)}
 // The resource lock serializes different request keys for the same entitlement.
 let previous=one_tx(&mut tx,"SELECT o.* FROM pan_paid_order o LEFT JOIN pan_paid_grant g ON g.order_id=o.order_id WHERE o.buyer_key=? AND o.resource_kind=? AND o.resource_ref=? AND o.resource_version=? AND o.owner_user_id=? AND (o.status='pending' OR g.status='active') ORDER BY o.created_at DESC LIMIT 1 FOR UPDATE",&[json!(buyer),json!(r.kind),json!(r.reference),json!(r.version),json!(r.owner)]).await?;
 if !previous.is_null(){let id=db::scalar(&previous["orderId"]);tx.commit().await?;return view(&order(app,&id).await?)}
 if r.price<db::num(&cfg["minPriceCents"])||r.price>db::num(&cfg["maxPriceCents"]){return Err(bad("资源价格已超出当前允许范围，请联系作者"))}
 if pay!="wallet"&&!methods(app).await?.as_array().is_some_and(|v|v.contains(&json!(pay))){return Err(bad("该支付方式暂未启用"))}
 let promoted=referrer(&mut tx,uid,&i.s("referralCode"),r.owner).await?;let(author,referral,platform)=split(r.price,db::num(&cfg["platformBps"]),db::num(&cfg["referralBps"]),promoted.is_some())?;
 let snapshot=json!({"name":r.name,"ref":i.s("ref"),"resourceUrl":r.url,"fileIds":r.files,"platformBps":cfg["platformBps"],"referralBps":cfg["referralBps"],"ownerCents":author,"referralCents":referral,"platformCents":platform,"referrerUserId":promoted});
 let id=auth::random_hex(16);let gateway=if pay=="wallet"{None}else{Some(format!("PF{id}"))};
 sqlx::query("INSERT INTO pan_paid_order(order_id,buyer_key,buyer_user_id,owner_user_id,resource_kind,resource_ref,resource_version,request_key,request_hash,amount_cents,pay_type,gateway_order,snapshot_json) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)")
 .bind(&id).bind(&buyer).bind(uid).bind(r.owner).bind(&r.kind).bind(&r.reference).bind(r.version).bind(&request).bind(&hash).bind(r.price).bind(&pay).bind(&gateway).bind(snapshot.to_string()).execute(&mut *tx).await?;
 if pay=="wallet"{let o=one_tx(&mut tx,"SELECT * FROM pan_paid_order WHERE order_id=?",&[json!(id)]).await?;fulfill_locked(&mut tx,&o).await?;tx.commit().await?;return view(&order(app,&id).await?)}
 tx.commit().await?;
 let attempt=crate::payment::create_business_as(app,uid,i,gateway.as_deref().unwrap(),r.price,&r.name,&pay,&format!("/pay/return?orderId={id}")).await;
 if attempt.is_err(){sqlx::query("UPDATE pan_paid_order SET last_error='网关结果未确定，请核对原订单，不要重复购买' WHERE order_id=?").bind(&id).execute(&app.pool).await?;}
 view(&order(app,&id).await?)
}
async fn fulfill_locked(tx:&mut Transaction<'_,MySql>,o:&Value)->Result<()>{
 if o["status"]=="fulfilled"{return Ok(())}let id=db::scalar(&o["orderId"]);let uid=o["buyerUserId"].as_i64();let owner=db::num(&o["ownerUserId"]);let amount=db::num(&o["amountCents"]);let pay=db::scalar(&o["payType"]);
 if pay!="wallet"{let received=one_tx(tx,"SELECT status,amount_cents,create_by FROM sys_payment_order WHERE out_trade_no=?",&[o["gatewayOrder"].clone()]).await?;if received["status"]!="paid"{return Err(bad("支付尚未确认"))}if db::num(&received["amountCents"])!=amount||db::num(&received["createBy"])!=uid.unwrap_or(0){return Err(bad("收款与购买订单不一致"))}}
 let s:Value=serde_json::from_str(&db::scalar(&o["snapshotJson"])).map_err(|_|bad("分账快照损坏"))?;
 let author=db::num(&s["ownerCents"]);let referral=db::num(&s["referralCents"]);let platform=db::num(&s["platformCents"]);let promoted=s["referrerUserId"].as_i64();
 if author<0||referral<0||platform<0||author.checked_add(referral).and_then(|v|v.checked_add(platform))!=Some(amount){return Err(bad("分账金额不守恒"))}
 // Acquire all wallet locks in stable order. A10 upload/purchase transactions take one wallet.
 let mut users=vec![owner];if let Some(uid)=uid.filter(|_|pay=="wallet"){users.push(uid)}if let Some(uid)=promoted.filter(|_|referral>0){users.push(uid)}users.sort();users.dedup();
 for user in users{sqlx::query("INSERT IGNORE INTO pan_wallet(user_id) VALUES(?)").bind(user).execute(&mut **tx).await?;sqlx::query("SELECT user_id FROM pan_wallet WHERE user_id=? FOR UPDATE").bind(user).fetch_one(&mut **tx).await?;}
 if pay=="wallet"{let uid=uid.ok_or_else(||bad("游客不能使用钱包"))?;crate::pan_billing::wallet_entry(tx,uid,-amount,&format!("paid:{id}:purchase"),"paid_purchase",&id,Some(uid),"购买文件或分享访问授权").await?;}
 for(role,user,cents,note)in[("owner",Some(owner),author,"资源销售收入"),("referrer",promoted,referral,"资源推荐收入"),("platform",None,platform,"平台服务收入")]{
  sqlx::query("INSERT INTO pan_paid_split(order_id,beneficiary,user_id,amount_cents) VALUES(?,?,?,?)").bind(&id).bind(role).bind(user).bind(cents).execute(&mut **tx).await?;
  if let Some(user)=user.filter(|_|cents>0){crate::pan_billing::wallet_entry(tx,user,cents,&format!("paid:{id}:{role}"),"paid_income",&id,uid,note).await?;}
 }
 let files=s["fileIds"].as_array().ok_or_else(||bad("购买成员快照无效"))?;if files.is_empty()||files.len()>100{return Err(bad("购买成员数量无效"))}
 sqlx::query("INSERT INTO pan_paid_grant(order_id,buyer_key,resource_kind,resource_ref,resource_version,owner_user_id,manifest_json) VALUES(?,?,?,?,?,?,?)")
 .bind(&id).bind(db::scalar(&o["buyerKey"])).bind(db::scalar(&o["resourceKind"])).bind(db::scalar(&o["resourceRef"])).bind(db::num(&o["resourceVersion"])).bind(owner).bind(json!(files).to_string()).execute(&mut **tx).await?;
 sqlx::query("UPDATE pan_paid_order SET status='fulfilled',paid_at=COALESCE(paid_at,NOW()),fulfilled_at=NOW(),last_error='' WHERE order_id=?").bind(&id).execute(&mut **tx).await?;Ok(())
}
pub async fn fulfill(app:&App,id:&str)->Result<()>{let mut tx=app.pool.begin().await?;let o=one_tx(&mut tx,"SELECT * FROM pan_paid_order WHERE order_id=? FOR UPDATE",&[json!(id)]).await?;if o.is_null(){return Err(AppError::missing())}fulfill_locked(&mut tx,&o).await?;tx.commit().await?;Ok(())}
pub async fn replay_once(app:&App)->Result<i64>{let ids:Vec<String>=sqlx::query_scalar("SELECT o.order_id FROM pan_paid_order o JOIN sys_payment_order p ON p.out_trade_no=o.gateway_order WHERE o.status='pending' AND o.attempts<5 AND p.status='paid' ORDER BY o.created_at LIMIT 50").fetch_all(&app.pool).await?;let mut done=0;for id in ids{if crate::drain::stopping(){break;}match fulfill(app,&id).await{Ok(())=>done+=1,Err(_)=>{sqlx::query("UPDATE pan_paid_order SET attempts=attempts+1,last_error='已收款，授权和收益待核对，可安全重放' WHERE order_id=? AND status='pending'").bind(id).execute(&app.pool).await?;}}}Ok(done)}
pub fn start(app:App){crate::drain::spawn(async move{let mut tick=tokio::time::interval(Duration::from_secs(15));while crate::drain::tick(&mut tick).await {if let Err(e)=replay_once(&app).await{tracing::warn!(status=e.0.as_u16(),"paid access fulfillment replay failed");}}});}
async fn query_order(app:&App,i:&Input,a:Option<&Actor>,id:&str,manage:bool)->Result<Value>{let o=if manage{order(app,id).await?}else{owns_order(app,i,a,id).await?};if o["status"]!="fulfilled"{let gateway=db::scalar(&o["gatewayOrder"]);if !gateway.is_empty(){crate::payment::reconcile_business(app,&gateway).await?;}fulfill(app,id).await?;}view(&order(app,id).await?)}
async fn referral_profile(app:&App,uid:i64)->Result<Value>{
 sqlx::query("INSERT IGNORE INTO pan_referral_profile(user_id,code) VALUES(?,?)").bind(uid).bind(auth::random_hex(16)).execute(&app.pool).await?;
 let profile=db::one(&app.pool,"SELECT p.code,l.referrer_user_id FROM pan_referral_profile p LEFT JOIN pan_referral_link l ON l.user_id=p.user_id WHERE p.user_id=?",&[json!(uid)]).await?;
 let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_referral_link WHERE referrer_user_id=?").bind(uid).fetch_one(&app.pool).await?;
 Ok(json!({"code":profile["code"],"url":format!("{}/?ref={}",app.url,db::scalar(&profile["code"])),"referrerUserId":profile["referrerUserId"],"invitedCount":count}))
}
async fn bind_referral(app:&App,a:&Actor,code:&str)->Result<Value>{
 if code.len()!=32||!code.bytes().all(|b|b.is_ascii_hexdigit()){return Err(bad("推荐码无效"))}
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT config_id FROM pan_paid_config WHERE config_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
 let target:Option<i64>=sqlx::query_scalar("SELECT p.user_id FROM pan_referral_profile p JOIN sys_user u ON u.user_id=p.user_id WHERE p.code=? AND u.status='0' AND u.delete_time IS NULL").bind(code).fetch_optional(&mut *tx).await?;let target=target.ok_or_else(||bad("推荐码无效"))?;if target==a.id(){return Err(bad("不能推荐自己"))}
 let old:Option<i64>=sqlx::query_scalar("SELECT referrer_user_id FROM pan_referral_link WHERE user_id=?").bind(a.id()).fetch_optional(&mut *tx).await?;if let Some(old)=old{if old!=target{return Err(bad("推荐关系已绑定，不能改写"))}tx.commit().await?;return referral_profile(app,a.id()).await}
 let mut next=Some(target);let mut seen=HashSet::new();for _ in 0..64{let Some(uid)=next else{break};if uid==a.id()||!seen.insert(uid){return Err(bad("推荐关系不能成环"))}next=sqlx::query_scalar("SELECT referrer_user_id FROM pan_referral_link WHERE user_id=?").bind(uid).fetch_optional(&mut *tx).await?;}
 if next.is_some(){return Err(bad("推荐关系链过长"))}
 sqlx::query("INSERT INTO pan_referral_link(user_id,referrer_user_id) VALUES(?,?)").bind(a.id()).bind(target).execute(&mut *tx).await?;tx.commit().await?;referral_profile(app,a.id()).await
}
fn public_config(c:&Value)->Value{json!({"enabled":db::num(&c["enabled"])==1,"platformBps":c["platformBps"],"referralBps":c["referralBps"],"minPriceCents":c["minPriceCents"],"maxPriceCents":c["maxPriceCents"]})}
async fn save_config(app:&App,a:&Actor,v:&Value)->Result<Value>{let p=v["platformBps"].as_i64().ok_or_else(||bad("比例须为整数基点"))?;let r=v["referralBps"].as_i64().ok_or_else(||bad("比例须为整数基点"))?;split(100,p,r,true)?;let min=v["minPriceCents"].as_i64().unwrap_or(0);let max=v["maxPriceCents"].as_i64().unwrap_or(0);if min<1||max<min||max>1_000_000{return Err(bad("价格范围必须在1–1000000分之间"))}
 sqlx::query("UPDATE pan_paid_config SET enabled=?,platform_bps=?,referral_bps=?,min_price_cents=?,max_price_cents=?,updated_by=? WHERE config_id=1").bind(v["enabled"].as_bool().unwrap_or(false)).bind(p).bind(r).bind(min).bind(max).bind(a.id()).execute(&app.pool).await?;Ok(public_config(&config(app).await?))}
async fn prices(app:&App,a:&Actor,i:&Input)->Result<Value>{
 let cfg=config(app).await?;let cents=i.body["priceCents"].as_i64().ok_or_else(||bad("价格须为整数分"))?;if cents<0||cents>0&&(cents<db::num(&cfg["minPriceCents"])||cents>db::num(&cfg["maxPriceCents"])){return Err(bad("价格不在允许范围内"))}
 let kind=i.s("kind");let maximum=match kind.as_str(){"file"=>200,"share"=>100,_=>return Err(bad("资源类型无效"))};a.require(if kind=="file"{"pan:file:edit"}else{"pan:share:edit"})?;
 let refs=i.body["refs"].as_array().filter(|r|!r.is_empty()&&r.len()<=maximum).ok_or_else(||bad("请选择允许数量的资源"))?;let mut succeeded=vec![];let mut failed=vec![];
 for r in refs{let id=db::scalar(r);match price_one(app,a,&kind,&id,cents).await{Ok(())=>succeeded.push(id),Err(e)=>failed.push(json!({"ref":id,"message":e.1}))}}
 Ok(json!({"succeeded":succeeded,"failed":failed}))
}
async fn price_one(app:&App,a:&Actor,kind:&str,r:&str,cents:i64)->Result<()>{if r.len()>64||r.is_empty()||!r.bytes().all(|v|v.is_ascii_alphanumeric()){return Err(AppError::missing())}let mut tx=app.pool.begin().await?;
 if kind=="file"{let owner:Option<Option<i64>>=sqlx::query_scalar("SELECT user_id FROM pan_files WHERE file_id=? AND deleted_at IS NULL FOR UPDATE").bind(r).fetch_optional(&mut *tx).await?;if owner!=Some(Some(a.id())){return Err(AppError::missing())}
  sqlx::query("INSERT INTO pan_file_access(file_id,price_cents) VALUES(?,?) ON DUPLICATE KEY UPDATE price_cents=VALUES(price_cents)").bind(r).bind(cents).execute(&mut *tx).await?;
 }else{let owner:Option<i64>=sqlx::query_scalar("SELECT user_id FROM pan_shares WHERE code=? AND deleted_at IS NULL FOR UPDATE").bind(r).fetch_optional(&mut *tx).await?;if owner!=Some(a.id()){return Err(AppError::missing())}sqlx::query("UPDATE pan_shares SET price_cents=? WHERE code=?").bind(cents).bind(r).execute(&mut *tx).await?;}
 sqlx::query("INSERT INTO pan_billing_event(event_key,user_id,action,actor_user_id,detail_json) VALUES(?,?,'resource_price',?,?)").bind(format!("price:{}",auth::random_hex(16))).bind(a.id()).bind(a.id()).bind(json!({"kind":kind,"ref":r,"priceCents":cents}).to_string()).execute(&mut *tx).await?;tx.commit().await?;Ok(())
}
fn pagination(i:&Input)->(i64,i64){let page=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,100000);let size=i.s("pageSize").parse::<i64>().unwrap_or(20).clamp(1,100);(page,size)}
async fn orders(app:&App,i:&Input,uid:Option<i64>)->Result<Value>{let(page,size)=pagination(i);let filter="FROM pan_paid_order o LEFT JOIN sys_payment_order p ON p.out_trade_no=o.gateway_order LEFT JOIN pan_paid_grant g ON g.order_id=o.order_id WHERE (? IS NULL OR o.buyer_user_id=?)";let args=[json!(uid),json!(uid)];let count=db::one(&app.pool,&format!("SELECT COUNT(*) AS total {filter}"),&args).await?;let mut args=args.to_vec();args.extend([json!(size),json!((page-1)*size)]);
 let records=db::rows(&app.pool,&format!("SELECT o.*,p.status AS gateway_status,p.pay_info,g.status AS grant_status {filter} ORDER BY o.created_at DESC,o.order_id DESC LIMIT ? OFFSET ?"),&args).await?;let mut rows=vec![];for o in records{let mut v=view(&o)?;if uid.is_none(){v["buyerUserId"]=o["buyerUserId"].clone();v["ownerUserId"]=o["ownerUserId"].clone();}rows.push(v)}Ok(json!({"code":200,"rows":rows,"total":count["total"]}))}
async fn earnings(app:&App,i:&Input,uid:Option<i64>)->Result<Value>{let(page,size)=pagination(i);let from="FROM pan_paid_split s JOIN pan_paid_order o ON o.order_id=s.order_id WHERE o.status='fulfilled' AND (? IS NULL OR s.user_id=?)";let args=[json!(uid),json!(uid)];
 let summary=db::one(&app.pool,&format!("SELECT COUNT(*) AS total,CAST(COALESCE(SUM(IF(s.beneficiary='owner',s.amount_cents,0)),0) AS SIGNED) AS owner_cents,CAST(COALESCE(SUM(IF(s.beneficiary='referrer',s.amount_cents,0)),0) AS SIGNED) AS referral_cents,CAST(COALESCE(SUM(IF(s.beneficiary='platform',s.amount_cents,0)),0) AS SIGNED) AS platform_cents,CAST(COALESCE(SUM(s.amount_cents),0) AS SIGNED) AS total_cents {from}"),&args).await?;
 let mut args=args.to_vec();args.extend([json!(size),json!((page-1)*size)]);let mut rows=db::rows(&app.pool,&format!("SELECT s.order_id,s.beneficiary,s.user_id,s.amount_cents,o.resource_kind,o.resource_ref,o.snapshot_json,s.created_at {from} ORDER BY s.created_at DESC,s.order_id DESC LIMIT ? OFFSET ?"),&args).await?;
 for row in &mut rows{let snap:Value=serde_json::from_str(&db::scalar(&row["snapshotJson"])).unwrap_or(Value::Null);row["name"]=snap["name"].clone();row.as_object_mut().unwrap().remove("snapshotJson");}
 Ok(json!({"code":200,"rows":rows,"total":summary["total"],"summary":{"ownerCents":summary["ownerCents"],"referralCents":summary["referralCents"],"platformCents":summary["platformCents"],"totalCents":summary["totalCents"]}}))
}
async fn grants(app:&App,i:&Input)->Result<Value>{let(page,size)=pagination(i);let total:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_grant").fetch_one(&app.pool).await?;let rows=db::rows(&app.pool,"SELECT g.order_id,o.buyer_user_id,g.owner_user_id,g.resource_kind,g.resource_ref,g.resource_version,g.status,g.revoked_by,g.revoke_reason,g.created_at FROM pan_paid_grant g JOIN pan_paid_order o ON o.order_id=g.order_id ORDER BY g.created_at DESC LIMIT ? OFFSET ?",&[json!(size),json!((page-1)*size)]).await?;Ok(json!({"code":200,"rows":rows,"total":total}))}
async fn revoke(app:&App,a:&Actor,i:&Input)->Result<()> {let id=i.s("orderId");let reason=i.s("reason").trim().to_string();if reason.is_empty()||reason.chars().count()>200{return Err(bad("请输入200字以内撤销原因"))}let mut tx=app.pool.begin().await?;
 let row=one_tx(&mut tx,"SELECT status,owner_user_id FROM pan_paid_grant WHERE order_id=? FOR UPDATE",&[json!(id)]).await?;if row.is_null(){return Err(AppError::missing())}
 if row["status"]=="active"{sqlx::query("UPDATE pan_paid_grant SET status='revoked',revoked_by=?,revoke_reason=? WHERE order_id=?").bind(a.id()).bind(&reason).bind(&id).execute(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_billing_event(event_key,user_id,order_id,action,actor_user_id,detail_json) VALUES(?,?,?,'paid_revoke',?,?)").bind(format!("revoke:{}",auth::random_hex(16))).bind(db::num(&row["ownerUserId"])).bind(id).bind(a.id()).bind(json!({"reason":reason}).to_string()).execute(&mut *tx).await?;}
 tx.commit().await?;Ok(())
}
pub async fn public_api(app:&App,i:&Input)->Result<Option<Response>>{
 let Some(path)=i.path.strip_prefix("pan/pay/")else{return Ok(None)};let a=actor(app,i).await?;
 // Support impersonation is explicitly read-only; API keys cannot authenticate here.
 if a.as_ref().is_some_and(|a|a.support_by.is_some())&&i.method.as_str()!="GET"{return Err(AppError::forbidden())}
 if i.method.as_str()!="GET"{if let Some(origin)=i.headers.get(header::ORIGIN).and_then(|v|v.to_str().ok()){if origin!=app.url{return Err(AppError::forbidden())}}app.gates.lock().unwrap().rate(format!("paid-checkout:{}",i.ip),60)?;}
 let value=match(i.method.as_str(),path){
  ("GET","quote")=>quote(app,i,a.as_ref()).await?,
  ("POST","orders")=>checkout(app,i,a.as_ref()).await?,
  ("GET",p)if p.starts_with("orders/")=>view(&owns_order(app,i,a.as_ref(),p.trim_start_matches("orders/")).await?)?,
  ("POST",p)if p.starts_with("orders/")&&p.ends_with("/query")=>query_order(app,i,a.as_ref(),p.trim_start_matches("orders/").trim_end_matches("/query"),false).await?,
  _=>return Err(AppError::missing()),
 };
 let mut response=Json(data(value)).into_response();response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
 if let Some(a)=&a{if a.support_by.is_none(){session_cookie(app,i,a,&mut response).await?;}}
 else if path=="quote"&&guest_hash(&i.headers).is_none(){set_cookie(app,&mut response,"pan_paid_guest",&auth::random_hex(32),365*86400)?;}
 Ok(Some(response))
}
pub async fn handle(app:&App,a:&Actor,i:&Input)->Result<Option<Response>>{
 let manage=i.path.starts_with("pan/manage/paid/");if !manage&&!i.path.starts_with("pan/paid/"){return Ok(None)}if a.api_credential{return Err(AppError::forbidden())}a.require(if manage{"pan:paid:manage"}else{"pan:paid:list"})?;
 if a.support_by.is_some()&&i.method.as_str()!="GET"{return Err(AppError::forbidden())}
 if i.method.as_str()!="GET"{app.gates.lock().unwrap().rate(format!("paid-user:{}",a.id()),120)?;}
 let path=i.path.trim_start_matches(if manage{"pan/manage/paid/"}else{"pan/paid/"});let result=match(i.method.as_str(),path,manage){
  ("GET","config",_)=>data(public_config(&config(app).await?)),
  ("PUT","config",true)=>{a.require("pan:paid:configure")?;data(save_config(app,a,&i.body).await?)},
  ("GET","orders",_)=>orders(app,i,if manage{None}else{Some(a.id())}).await?,
  ("GET","earnings",_)=>earnings(app,i,if manage{None}else{Some(a.id())}).await?,
  ("GET","referral",false)=>{if a.support_by.is_some(){return Err(AppError::forbidden())}data(referral_profile(app,a.id()).await?)},
  ("POST","referral",false)=>{a.require("pan:paid:referral")?;data(bind_referral(app,a,&i.s("code")).await?)},
  ("PUT","prices",false)=>{a.require("pan:paid:price")?;data(prices(app,a,i).await?)},
  ("GET","grants",true)=>grants(app,i).await?,
  ("POST","grants/revoke",true)=>{a.require("pan:paid:revoke")?;revoke(app,a,i).await?;crate::ok()},
  ("POST",p,true)if p.starts_with("orders/")&&p.ends_with("/query")=>{a.require("pan:paid:reconcile")?;data(query_order(app,i,Some(a),p.trim_start_matches("orders/").trim_end_matches("/query"),true).await?)},
  ("POST","replay",true)=>{a.require("pan:paid:reconcile")?;data(json!({"fulfilled":replay_once(app).await?}))},
  _=>return Err(AppError::missing()),
 };Ok(Some(Json(result).into_response()))
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn splits_conserve_cents_and_commission_is_inside_platform(){for cents in [1,5,99,100,101,1000000]{let(a,r,p)=split(cents,2000,500,true).unwrap();assert_eq!(a+r+p,cents);assert_eq!(a,cents-cents*2000/10000);assert_eq!(r,cents*500/10000);}assert!(split(100,2000,2001,true).is_err());assert_eq!(split(100,2000,500,false).unwrap(),(80,0,20));}
 #[test]fn empty_share_context_never_exempts_file_price(){let c=SharePurchaseContext{files:HashSet::new()};assert!(!c.covers("a"));}
 #[test]fn cookie_is_opaque_and_scoped(){let mut h=HeaderMap::new();h.insert(header::COOKIE,HeaderValue::from_static("pan_paid_guest=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; other=ok"));assert_eq!(guest_hash(&h),Some(auth::token_hash(&"a".repeat(64))));h.insert(header::COOKIE,HeaderValue::from_static("pan_paid_guest=short"));assert!(guest_hash(&h).is_none());}
}
