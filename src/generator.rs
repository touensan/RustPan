//! Metadata-only generation: never executes submitted SQL or writes generated code into the server.
use crate::{App, AppError, Input, Result, auth::Actor, data, db, ok};
use axum::{
    Json,
    http::header,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
};
async fn tables(app: &App) -> Result<Vec<Value>> {
    db::rows(&app.pool,"SELECT TABLE_NAME AS table_name,TABLE_COMMENT AS table_comment,CREATE_TIME AS create_time FROM information_schema.TABLES WHERE TABLE_SCHEMA=DATABASE() AND TABLE_TYPE='BASE TABLE' AND TABLE_NAME NOT LIKE '\\_%' ORDER BY TABLE_NAME",&[]).await
}
async fn table(app: &App, name: &str) -> Result<()> {
    if !db::identifiers(name) || !tables(app).await?.iter().any(|r| r["tableName"] == name) {
        return Err(AppError::bad("数据库表名无效"));
    }
    Ok(())
}
async fn raw_columns(app: &App, name: &str) -> Result<Vec<Value>> {
    table(app, name).await?;
    let rows=db::rows(&app.pool,"SELECT COLUMN_NAME AS column_name,COLUMN_TYPE AS column_type,DATA_TYPE AS data_type,COLUMN_COMMENT AS column_comment,IS_NULLABLE AS nullable,COLUMN_KEY AS key_type,EXTRA AS extra FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=? ORDER BY ORDINAL_POSITION",&[json!(name)]).await?;
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(i, mut r)| {
            r["columnId"] = json!(i + 1);
            r["sort"] = json!(i + 1);
            r["javaField"] = json!(db::camel(&db::scalar(&r["columnName"])));
            r["javaType"] = json!(rust_type(&r));
            r["isPk"] = json!(if r["keyType"] == "PRI" { "1" } else { "0" });
            r["isIncrement"] = json!(if r["extra"] == "auto_increment" {
                "1"
            } else {
                "0"
            });
            for k in ["isInsert", "isEdit", "isList"] {
                r[k] = json!("1");
            }
            for k in ["isRequired", "isQuery"] {
                r[k] = json!("0");
            }
            r["queryType"] = json!("EQ");
            r["htmlType"] = json!("input");
            r
        })
        .collect())
}
fn sensitive_column(name:&str)->bool{
 let name=name.to_ascii_lowercase();["password","secret","token","private_key","setting_value","config_value","value_cipher","auth_cipher","api_key","access_key","app_key","merchant_key","credential"].iter().any(|part|name.contains(part))
}
async fn columns(app:&App,name:&str)->Result<Vec<Value>>{
 let mut rows=raw_columns(app,name).await?;
 let saved=db::rows(&app.pool,"SELECT c.* FROM gen_table_column c JOIN gen_table t ON t.table_id=c.table_id WHERE t.table_name=?",&[json!(name)]).await?;
 for row in &mut rows{
  if let Some(c)=saved.iter().find(|c|c["columnName"]==row["columnName"]){
   for key in ["columnId","columnComment","sort","isList"]{row[key]=c[key].clone();}
   row["javaField"]=c["jsonField"].clone();
  }
  let protected=sensitive_column(&db::scalar(&row["columnName"]));row["protected"]=json!(protected);
  if protected{row["isList"]=json!("0");}
 }
 rows.sort_by_key(|r|db::num(&r["sort"]));Ok(rows)
}
async fn sync_columns(app:&App,name:&str)->Result<Value>{
 let current=raw_columns(app,name).await?;
 if current.len()>1000{return Err(AppError::bad("单表最多处理1000列"));}
 let mut tx=app.pool.begin().await?;
 let table_id:Option<u64>=sqlx::query_scalar("SELECT table_id FROM gen_table WHERE table_name=? FOR UPDATE").bind(name).fetch_optional(&mut *tx).await?;
 let table_id=table_id.ok_or_else(AppError::missing)?;
 let old:Vec<String>=sqlx::query_scalar("SELECT column_name FROM gen_table_column WHERE table_id=?").bind(table_id).fetch_all(&mut *tx).await?;
 let names=current.iter().map(|c|db::scalar(&c["columnName"])).collect::<Vec<_>>();let mut added=0;let mut removed=0;
 for c in &current{let column=db::scalar(&c["columnName"]);
  added+=sqlx::query("INSERT IGNORE INTO gen_table_column(table_id,column_name,column_comment,json_field,is_list,sort) VALUES(?,?,?,?,?,?)").bind(table_id).bind(&column).bind(db::scalar(&c["columnComment"]).chars().take(255).collect::<String>()).bind(db::scalar(&c["javaField"])).bind(if sensitive_column(&column){"0"}else{"1"}).bind(db::num(&c["sort"])).execute(&mut *tx).await?.rows_affected();
 }
 for column in &old{if !names.contains(column){removed+=sqlx::query("DELETE FROM gen_table_column WHERE table_id=? AND column_name=?").bind(table_id).bind(column).execute(&mut *tx).await?.rows_affected();}}
 tx.commit().await?;Ok(json!({"added":added,"removed":removed,"retained":current.len().saturating_sub(added as usize),"total":current.len()}))
}
fn validate_columns(incoming:&[Value],current:&[Value])->Result<()>{
 if incoming.len()!=current.len()||incoming.len()>1000{return Err(AppError::bad("数据库字段已变更，请同步后重新编辑"));}
 let mut seen=std::collections::HashSet::new();let mut json_names=std::collections::HashSet::new();
 for c in incoming{let name=db::scalar(&c["columnName"]);let json_name=db::scalar(&c["javaField"]);
  if !seen.insert(name.clone())||!current.iter().any(|r|r["columnName"]==name){return Err(AppError::bad("字段不属于当前数据表"));}
  if !db::identifiers(&json_name)||json_name.len()>64||db::scalar(&c["columnComment"]).chars().count()>255||!matches!(db::scalar(&c["isList"]).as_str(),"0"|"1"){return Err(AppError::bad("字段JSON名称、描述或选择状态无效"));}
  if let Some(actual)=current.iter().find(|r|r["columnName"]==name){if !c["javaType"].is_null()&&db::scalar(&c["javaType"])!=rust_type(actual){return Err(AppError::bad("Rust类型由数据库定义推导，请同步元数据"));}}
  if c["isList"]=="1"{if sensitive_column(&name){return Err(AppError::bad("密码、密钥、授权和私有配置字段不能生成"));}if !json_names.insert(json_name){return Err(AppError::bad("生成字段的JSON名称不能重复"));}}
 }
 if !incoming.iter().any(|c|c["isList"]=="1"){return Err(AppError::bad("至少选择一个可生成字段"));}Ok(())
}
fn rust_type(c: &Value) -> String {
    let base = match db::scalar(&c["dataType"]).as_str() {
        "bigint" | "int" | "smallint" | "tinyint" | "mediumint" => {
            if db::scalar(&c["columnType"]).contains("unsigned") {
                "u64"
            } else {
                "i64"
            }
        }
        "float" | "double" => "f64",
        "datetime" | "timestamp" => "chrono::NaiveDateTime",
        "date" => "chrono::NaiveDate",
        "blob" | "binary" | "varbinary" => "Vec<u8>",
        _ => "String",
    };
    if c["nullable"] == "YES" {
        format!("Option<{base}>")
    } else {
        base.into()
    }
}
async fn record(app: &App, id: &str) -> Result<Value> {
    let r = db::one(
        &app.pool,
        "SELECT * FROM gen_table WHERE table_id=?",
        &[json!(id)],
    )
    .await?;
    if r.is_null() {
        return Err(AppError::missing());
    }
    Ok(r)
}
fn class_valid(name: &str) -> bool {
    db::identifiers(name) && name != "Self" && name.as_bytes()[0].is_ascii_uppercase()
}
async fn files(app: &App, r: &Value) -> Result<BTreeMap<String, String>> {
    let name = db::scalar(&r["tableName"]);
    let class = db::scalar(&r["className"]);
    if !class_valid(&class) {
        return Err(AppError::bad("类名必须以大写字母开头"));
    }
    let cols = columns(app, &name).await?;
    validate_columns(&cols,&raw_columns(app,&name).await?)?;
    let pks = cols.iter().filter(|c| c["isPk"] == "1").collect::<Vec<_>>();
    if pks.len() != 1 {
        return Err(AppError::bad("首版生成器要求单列主键"));
    }
    let pk = db::scalar(&pks[0]["columnName"]);
    if !db::identifiers(&pk){return Err(AppError::bad("Rust模板暂不支持含特殊字符的主键列名"));}
    let safe=cols.iter().filter(|c|c["isList"]=="1"&&!sensitive_column(&db::scalar(&c["columnName"]))).collect::<Vec<_>>();
    if safe.iter().any(|c|!db::identifiers(&db::scalar(&c["columnName"])) || ["self","Self","super","crate","_"].contains(&db::scalar(&c["columnName"]).as_str())){return Err(AppError::bad("Rust模板暂不支持含特殊字符的物理列名"));}
    if safe.is_empty() {
        return Err(AppError::bad("没有可生成的公开字段"));
    }
    let fieldnames = safe
        .iter()
        .map(|c| {
            let name = db::scalar(&c["columnName"]);
            if ["decimal", "json", "enum", "set"].contains(&db::scalar(&c["dataType"]).as_str()) {
                format!("CAST(`{name}` AS CHAR) AS `{name}`")
            } else {
                format!("`{name}`")
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let fields=safe.iter().map(|c|{
        let comment=db::scalar(&c["columnComment"]).lines().map(|line|format!("    /// {}",line.trim())).collect::<Vec<_>>().join("\n");
        format!("{comment}\n    #[serde(rename = {})]\n    pub r#{}: {},",serde_json::to_string(&db::scalar(&c["javaField"])).unwrap(),db::scalar(&c["columnName"]),rust_type(c))
    }).collect::<Vec<_>>().join("\n");
    let model = format!(
        "// Generated from {name}; review column types and data access before integration.\n#[derive(Debug, serde::Serialize, sqlx::FromRow)]\n#[serde(rename_all = \"camelCase\")]\npub struct {class} {{\n{fields}\n}}\n"
    );
    let service = format!(
        "// Add authorization and data-scope conditions before exposing these queries.\nuse sqlx::MySqlPool;\nuse super::model::{class};\n\npub async fn list(pool: &MySqlPool, page: i64, size: i64) -> Result<Vec<{class}>, sqlx::Error> {{\n    let size = size.clamp(1, 100);\n    sqlx::query_as::<_, {class}>(\"SELECT {fieldnames} FROM `{name}` ORDER BY `{pk}` LIMIT ? OFFSET ?\")\n        .bind(size).bind((page.clamp(1, 100000) - 1) * size).fetch_all(pool).await\n}}\n"
    );
    let readme = format!(
        "# {class} 生成结果\n\n表：{name}。包含 SQLx 数据模型和分页查询示例；不是完整 CRUD，也不会自动注册路由或部署。\n\n接入前请核对 unsigned/decimal/enum 等列类型，补充写入验证、按钮权限和数据范围。密码、令牌、密钥及系统配置内容列已排除。字段选择、JSON名称、注释和顺序来自已保存元数据；同步数据库保留现存列的设置并添加新列、移除失效列。Rust类型由当前数据库定义推导，不接受任意类型代码。当前只生成单表模型、分页查询与元数据，不生成Java、树表、主子表、前端CRUD或自动写入服务器目录。\n"
    );
    Ok(BTreeMap::from([
        ("model.rs".into(), model),
        ("service.rs".into(), service),
        ("README.md".into(), readme),
        ("metadata.json".into(),serde_json::to_string_pretty(&json!({"table":r,"columns":cols})).map_err(|_|AppError::bad("元数据序列化失败"))?),
    ]))
}
pub async fn handle(app: &App, a: &Actor, i: &Input) -> Result<Response> {
    a.require("tool:gen:list")?;
    a.superuser()?;
    let suffix = i
        .path
        .strip_prefix("tool/gen")
        .unwrap_or("")
        .trim_matches('/');
    let permission=match(i.method.as_str(),suffix){("POST","importTable")=>"tool:gen:import",("PUT",_)=>"tool:gen:edit",("DELETE",_)=>"tool:gen:remove",(_,p)if p.starts_with("preview/")=>"tool:gen:preview",(_,p)if p.starts_with("synchDb/")=>"tool:gen:edit",(_,p)if p.starts_with("genCode/")||p=="batchGenCode"=>"tool:gen:code",_=>"tool:gen:list"};a.require(permission)?;
    let v = match (i.method.as_str(), suffix) {
        ("GET", "db/list") => {
            let rows = tables(app)
                .await?
                .into_iter()
                .filter(|r| db::scalar(&r["tableName"]).contains(&i.s("tableName")))
                .collect::<Vec<_>>();
            let size = i.s("pageSize").parse::<usize>().unwrap_or(10).clamp(1, 100);
            let page = i
                .s("pageNum")
                .parse::<usize>()
                .unwrap_or(1)
                .clamp(1, 100000);
            json!({"code":200,"total":rows.len(),"rows":rows.into_iter().skip((page-1)*size).take(size).collect::<Vec<_>>()})
        }
        ("GET", "list") => {
            let size=i.s("pageSize").parse::<i64>().unwrap_or(10).clamp(1,100);
            let page=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,100000);
            let name=json!(format!("%{}%",i.s("tableName")));let comment=json!(format!("%{}%",i.s("tableComment")));
            let total=db::one(&app.pool,"SELECT COUNT(*) total FROM gen_table WHERE table_name LIKE ? AND table_comment LIKE ?",&[name.clone(),comment.clone()]).await?;
            let column=match i.s("orderByColumn").as_str(){"tableId"=>"table_id","tableName"=>"table_name","tableComment"=>"table_comment",_=>"create_time"};
            let direction=if matches!(i.s("isAsc").as_str(),"ascending"|"asc"){"ASC"}else{"DESC"};
            let rows=db::rows(&app.pool,&format!("SELECT * FROM gen_table WHERE table_name LIKE ? AND table_comment LIKE ? ORDER BY {column} {direction},table_id DESC LIMIT ? OFFSET ?"),&[name,comment,json!(size),json!((page-1)*size)]).await?;
            json!({"code":200,"total":total["total"],"rows":rows})
        }
        ("POST", "importTable") => {
            let names = i.s("tables");
            let names = names.split(',').collect::<Vec<_>>();
            if names.len() > 20 {
                return Err(AppError::bad("一次最多导入 20 张表"));
            }
            for name in &names {
                table(app, name).await?;
            }
            let mut tx = app.pool.begin().await?;
            for name in &names {
                let class = db::camel(&format!("_{name}"));
                db::query("INSERT IGNORE INTO gen_table (table_name,table_comment,class_name,business_name,function_name) VALUES (?,?,?,?,?)",&[json!(name),json!(name),json!(class),json!(name),json!(name)]).execute(&mut *tx).await?;
            }
            tx.commit().await?;
            for name in names {sync_columns(app,name).await?;}
            ok()
        }
        ("POST", "createTable") => {
            return Err(AppError::bad("请通过 migrations 创建表，再导入元数据"));
        }
        ("GET", p) if p.starts_with("preview/") => data(json!(
            files(app, &record(app, p.trim_start_matches("preview/")).await?).await?
        )),
        ("GET", p) if p.starts_with("synchDb/") => {
            let name = p.trim_start_matches("synchDb/");
            data(sync_columns(app,name).await?)
        }
        ("GET", "batchGenCode") | ("GET", _)
            if suffix.starts_with("genCode/") || suffix == "batchGenCode" =>
        {
            let names = if suffix == "batchGenCode" {
                i.s("tables")
            } else {
                suffix.trim_start_matches("genCode/").into()
            };
            let names = names.split(',').collect::<Vec<_>>();
            if names.len() > 20 {
                return Err(AppError::bad("每次最多 20 张表"));
            }
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let mut generated_bytes=0usize;
            for name in names {
                table(app, name).await?;
                let r = db::one(
                    &app.pool,
                    "SELECT * FROM gen_table WHERE table_name=?",
                    &[json!(name)],
                )
                .await?;
                if r.is_null() {
                    return Err(AppError::missing());
                }
                for (path, text) in files(app, &r).await? {
                    generated_bytes=generated_bytes.saturating_add(text.len());if generated_bytes>16*1024*1024{return Err(AppError::bad("生成元数据超过16MiB，请减少单次表数量"));}
                    zip.start_file(
                        format!("{name}/{path}"),
                        zip::write::SimpleFileOptions::default(),
                    )
                    .map_err(|_| AppError::bad("压缩失败"))?;
                    zip.write_all(text.as_bytes())
                        .map_err(|_| AppError::bad("压缩失败"))?;
                }
            }
            let bytes = zip
                .finish()
                .map_err(|_| AppError::bad("压缩失败"))?
                .into_inner();
            return Ok((
                [
                    (header::CONTENT_TYPE, "application/zip"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=rustpan-generated.zip",
                    ),
                ],
                bytes,
            )
                .into_response());
        }
        ("PUT", "") => {
            record(app, &i.s("tableId")).await?;
            if !class_valid(&i.s("className"))
                || !db::identifiers(&i.s("moduleName"))
                || !db::identifiers(&i.s("businessName"))
            {
                return Err(AppError::bad("类名、模块名、业务名无效"));
            }
            for k in ["tableComment", "functionName", "functionAuthor"] {
                if i.s(k).chars().count() > 100 {
                    return Err(AppError::bad("描述过长"));
                }
            }
            let existing=record(app,&i.s("tableId")).await?;
            if !i.s("tableName").is_empty()&&i.s("tableName")!=db::scalar(&existing["tableName"]){return Err(AppError::bad("表名不能在元数据编辑中变更"));}
            if !matches!(i.s("tplCategory").as_str(),""|"crud")||!matches!(i.s("genType").as_str(),""|"0"){return Err(AppError::bad("当前仅支持Rust单表模板与ZIP下载"));}
            let current=raw_columns(app,&db::scalar(&existing["tableName"])).await?;
            let incoming=i.body.get("columns").and_then(Value::as_array).ok_or_else(||AppError::bad("请提交完整字段配置"))?;
            validate_columns(incoming,&current)?;
            let mut tx=app.pool.begin().await?;
            sqlx::query("SELECT table_id FROM gen_table WHERE table_id=? FOR UPDATE").bind(db::num(&existing["tableId"])).fetch_one(&mut *tx).await?;
            db::query("UPDATE gen_table SET class_name=?,module_name=?,business_name=?,table_comment=?,function_name=?,function_author=?,tpl_category='crud' WHERE table_id=?",&[i.value("className"),i.value("moduleName"),i.value("businessName"),i.value("tableComment"),i.value("functionName"),i.value("functionAuthor"),i.value("tableId")]).execute(&mut *tx).await?;
            for (position,c) in incoming.iter().enumerate(){sqlx::query("INSERT INTO gen_table_column(table_id,column_name,column_comment,json_field,is_list,sort) VALUES(?,?,?,?,?,?) ON DUPLICATE KEY UPDATE column_comment=VALUES(column_comment),json_field=VALUES(json_field),is_list=VALUES(is_list),sort=VALUES(sort)").bind(db::num(&existing["tableId"])).bind(db::scalar(&c["columnName"])).bind(db::scalar(&c["columnComment"])).bind(db::scalar(&c["javaField"])).bind(db::scalar(&c["isList"])).bind(position as i32+1).execute(&mut *tx).await?;}
            tx.commit().await?;
            ok()
        }
        ("DELETE", ids) => {
            let ids = db::ids(ids)?;
            let mut tx=app.pool.begin().await?;
            for name in ["gen_table_column","gen_table"]{db::query(&format!("DELETE FROM {name} WHERE table_id IN ({})",db::placeholders(ids.len())),&ids).execute(&mut *tx).await?;}
            tx.commit().await?;
            ok()
        }
        ("GET", id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            let r = record(app, id).await?;
            data(
                json!({"rows":columns(app,&db::scalar(&r["tableName"])).await?,"info":r,"tables":db::rows(&app.pool,"SELECT * FROM gen_table ORDER BY table_id LIMIT 100",&[]).await?}),
            )
        }
        _ => return Err(AppError::missing()),
    };
    Ok(Json(v).into_response())
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn column_selection_is_validated_and_sensitive_fields_stay_excluded(){
  let schema=vec![json!({"columnName":"id","dataType":"bigint","nullable":"NO"}),json!({"columnName":"value_cipher","dataType":"text","nullable":"YES"})];
  let mut input=vec![json!({"columnName":"id","columnComment":"标识","javaField":"entryId","javaType":"i64","isList":"1"}),json!({"columnName":"value_cipher","columnComment":"密文","javaField":"valueCipher","javaType":"Option<String>","isList":"0"})];
  assert!(validate_columns(&input,&schema).is_ok());input[1]["isList"]=json!("1");assert!(validate_columns(&input,&schema).is_err());input[1]["isList"]=json!("0");input[0]["javaType"]=json!("String; unsafe {}");assert!(validate_columns(&input,&schema).is_err());
 }
 #[test]fn generator_types_and_identifiers_are_explicit(){assert!(!class_valid("Self"));assert!(class_valid("Document"));assert_eq!(rust_type(&json!({"dataType":"bigint","columnType":"bigint unsigned","nullable":"YES"})),"Option<u64>");assert!(sensitive_column("access_token"));assert!(sensitive_column("auth_cipher"));assert!(!sensitive_column("document_name"));}
}
