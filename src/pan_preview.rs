//! Bounded, strict decoding. A model may select a verified candidate, never a URL or executable parser.
use crate::{App, Result, pan_files::FileAccess};
use encoding_rs::{Encoding, UTF_8, UTF_16LE, UTF_16BE, GB18030, BIG5, SHIFT_JIS, EUC_KR, WINDOWS_1252};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Candidate { pub encoding: String, pub text: String }

pub fn text_extension(ext: &str) -> bool {
    ["txt","md","csv","json","log","yaml","yml","xml","srt","vtt","ini","toml","sql","rs","py","js","ts","css","html","htm","sh","bat","ps1","php"].contains(&ext)
}

fn readable(text: &str) -> bool {
    if text.is_empty() { return true; }
    let total = text.chars().count();
    let bad = text.chars().filter(|c| (*c < ' ' && !matches!(c, '\n'|'\r'|'\t')) || matches!(*c, '\u{7f}'..='\u{9f}'|'\u{fffd}')).count();
    bad == 0 && text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_ascii_punctuation() || matches!(*c,'\u{3000}'..='\u{303f}'|'\u{ff00}'..='\u{ffef}')).count() * 100 >= total * 85
}

fn decode(bytes: &[u8], enc: &'static Encoding, truncated: bool) -> Option<String> {
    let mut decoder = enc.new_decoder_with_bom_removal();
    let mut out = String::with_capacity(bytes.len().saturating_mul(4).saturating_add(16));
    let (result, _) = decoder.decode_to_string_without_replacement(bytes, &mut out, !truncated);
    if matches!(result, encoding_rs::DecoderResult::Malformed(..)|encoding_rs::DecoderResult::OutputFull) || !readable(&out) { None } else { Some(out) }
}

pub fn candidates(bytes: &[u8], truncated: bool) -> Vec<Candidate> {
    let mut output = Vec::new();
    let bom = if bytes.starts_with(&[0xff,0xfe]) { Some(UTF_16LE) } else if bytes.starts_with(&[0xfe,0xff]) { Some(UTF_16BE) } else if bytes.starts_with(&[0xef,0xbb,0xbf]) { Some(UTF_8) } else { None };
    if let Some(enc) = bom {
        if let Some(text) = decode(bytes,enc,truncated) { output.push(Candidate { encoding:enc.name().to_ascii_lowercase(), text }); }
        return output;
    }
    // BOM-less UTF-16 is plausible only with consistent alternating NULs.
    let pairs = bytes.len()/2;
    if pairs > 1 {
        let even = bytes.chunks_exact(2).filter(|p|p[0]==0).count();
        let odd = bytes.chunks_exact(2).filter(|p|p[1]==0).count();
        for (enc,count,other) in [(UTF_16LE,odd,even),(UTF_16BE,even,odd)] {
            if count*4>pairs && other*20<pairs {
                if let Some(text)=decode(bytes,enc,truncated) { return vec![Candidate{encoding:enc.name().to_ascii_lowercase(),text}]; }
            }
        }
    }
    if bytes.iter().any(|b| *b<0x20 && !matches!(b,9|10|13)) { return output; }
    for enc in [UTF_8,GB18030,BIG5,SHIFT_JIS,EUC_KR,WINDOWS_1252] {
        if let Some(text)=decode(bytes,enc,truncated) {
            if !output.iter().any(|c|c.text==text) { output.push(Candidate{encoding:enc.name().to_ascii_lowercase(),text}); }
            if enc==UTF_8 { break; }
        }
    }
    output
}

pub fn kind(detected:&str,ext:&str)->&'static str {
    match detected {
        "text"|"unknown" if ext=="svg"=>"image",
        "text"|"script"=>"text", "png"|"jpeg"|"gif"|"webp"|"avif"=>"image",
        "video"=>"video", "audio"=>"audio", "pdf"=>"pdf",
        _ if text_extension(ext)=>"text",
        _=>"unsupported",
    }
}

pub fn profile(row:&FileAccess,detected:&str,candidates:&[Candidate])->Value {
    let kind=kind(detected,&row.extension);
    json!({"objectDigest":row.sha256.as_deref().unwrap_or(&row.md5),"kind":kind,
        "encoding":candidates.first().map(|c|c.encoding.as_str()).unwrap_or(""),
        "status":if kind=="text"&&candidates.is_empty(){"unreadable"}else{"detected"},"source":"parser"})
}

pub async fn stored(app:&App,row:&FileAccess)->Result<Value> {
    let value:Option<String>=sqlx::query_scalar("SELECT profile_json FROM pan_file_preview_profiles WHERE file_id=? AND object_digest=?")
        .bind(&row.file_id).bind(row.sha256.as_deref().unwrap_or(&row.md5)).fetch_optional(&app.pool).await?;
    let mut result=value.and_then(|v|serde_json::from_str::<Value>(&v).ok()).unwrap_or(Value::Null);
    if let Some(map)=result.as_object_mut(){map.remove("objectDigest");}
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn svg_preview_is_an_image_only_for_non_executable_content(){
        assert_eq!(kind("text","svg"),"image");
        assert_eq!(kind("unknown","svg"),"image");
        assert_ne!(kind("script","svg"),"image");
    }
    #[test] fn decodes_chinese_and_bom_text(){
        let (gb,_,_)=GB18030.encode("这是正常的中文正文，包含完整说明。");
        assert!(candidates(&gb,false).iter().any(|c|c.encoding=="gb18030"&&c.text=="这是正常的中文正文，包含完整说明。"));
        let mut utf16=vec![0xff,0xfe];for c in "中文测试".encode_utf16(){utf16.extend(c.to_le_bytes());}
        assert_eq!(candidates(&utf16,false)[0].text,"中文测试");
    }
    #[test] fn binary_is_not_text(){assert!(candidates(&(0..=255).cycle().take(4096).collect::<Vec<u8>>(),false).is_empty());}
    #[test] fn range_boundary_is_not_invalid_encoding(){let bytes="正常文本中文".as_bytes();assert_eq!(candidates(&bytes[..bytes.len()-1],true)[0].text,"正常文本中");}
    #[test] fn wrong_bom_does_not_fall_back_to_gibberish(){assert!(candidates(&[0xff,0xfe,0,0,1],false).is_empty());}
}
