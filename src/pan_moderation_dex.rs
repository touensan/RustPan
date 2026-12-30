//! Bounded static DEX evidence. Never executes uploaded bytecode.
//! Layout: https://source.android.com/docs/core/runtime/dex-format
use serde_json::{Value,json};
use sha1::{Digest,Sha1};

pub(super) fn material(bytes:&[u8])->Option<(String,Value)> {
    let word=|at:usize|->Option<usize>{Some(u32::from_le_bytes(bytes.get(at..at+4)?.try_into().ok()?) as usize)};
    if bytes.len()<112||bytes.len()>64*1024*1024||!bytes.starts_with(b"dex\n")||bytes[7]!=0{return None}
    let version=std::str::from_utf8(&bytes[4..7]).ok()?;
    if !["035","037","038","039","040"].contains(&version)||word(32)?!=bytes.len()||word(36)?!=112||word(40)?!=0x12345678{return None}
    if Sha1::digest(&bytes[32..]).as_slice()!=&bytes[12..32]{return None}
    let (mut a,mut b)=(1u32,0u32);
    for chunk in bytes[12..].chunks(5552){for &v in chunk{a+=u32::from(v);b+=a;}a%=65521;b%=65521;}
    if word(8)?!=((b<<16)|a) as usize{return None}
    for (at,width) in [(56,4),(64,4),(72,12),(80,8),(88,8),(96,32),(104,1)] {
        let count=word(at)?;let offset=word(at+4)?;
        if count==0 {if offset!=0{return None}}else if offset<112||offset.checked_add(count.checked_mul(width)?)?>bytes.len(){return None}
    }
    let count=word(56)?;let offset=word(60)?;let data_start=word(108)?;
    if count>200_000{return None}
    let mut text=String::new();let mut sampled=0;
    // Validate every string offset/terminator even after the model text budget is full.
    for index in 0..count {
        let mut at=word(offset+index*4)?;
        if at<data_start{return None}
        let mut terminated=false;
        for _ in 0..5 {let v=*bytes.get(at)?;at+=1;if v&0x80==0{terminated=true;break}}
        if !terminated{return None}
        let remaining=bytes.get(at..)?;
        let length=remaining.iter().take(65537).position(|v|*v==0)?;
        if text.len()<48000 {
            let value=String::from_utf8_lossy(&remaining[..length]);
            let value:String=value.chars().filter(|c|!c.is_control()).take(2000).collect();
            text.push_str(&value);text.push('\n');sampled+=1;
        }
    }
    let classes=word(96)?;let methods=word(88)?;
    Some((format!("DEX {version} 字节码；已校验文件长度、SHA1、Adler32、表边界与字符串位置。类 {classes}、方法 {methods}、字符串 {count}。以下仅为静态字符串，不是运行结果或完整行为分析：\n{text}"),json!({"binaryStructureValidated":true,"tool":"bounded_dex_v1","version":version,"classes":classes,"methods":methods,"strings":count,"sampledStrings":sampled,"coverage":"checksums, table bounds and bounded string evidence; bytecode not executed or exhaustively analyzed"})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture()->Vec<u8>{
        let mut b=vec![0u8;124];b[..8].copy_from_slice(b"dex\n035\0");
        for (at,n) in [(32,124u32),(36,112),(40,0x12345678),(56,1),(60,112),(104,8),(108,116),(112,116)]{b[at..at+4].copy_from_slice(&n.to_le_bytes());}
        b[116..124].copy_from_slice(b"\x06hello!\0");sign(&mut b);b
    }
    fn sign(b:&mut [u8]){let hash=Sha1::digest(&b[32..]);b[12..32].copy_from_slice(&hash);let(mut a,mut c)=(1u32,0u32);for &v in &b[12..]{a=(a+v as u32)%65521;c=(c+a)%65521;}b[8..12].copy_from_slice(&((c<<16)|a).to_le_bytes());}
    #[test] fn valid_dex_has_bounded_static_evidence(){let(t,e)=material(&fixture()).unwrap();assert!(t.contains("hello!"));assert_eq!(e["strings"],1);}
    #[test] fn corrupt_or_out_of_bounds_dex_is_not_evidence(){let mut b=fixture();b[120]^=1;assert!(material(&b).is_none());let mut b=fixture();b[112..116].copy_from_slice(&u32::MAX.to_le_bytes());sign(&mut b);assert!(material(&b).is_none());}
}
