//! Bounded static evidence for unfamiliar resources. Never execute upload code.
use serde_json::{Value,json};
use std::path::Path;
use tokio::{fs,io::{AsyncReadExt,AsyncSeekExt}};

fn strings(bytes:&[u8])->String {
    let mut output=String::new();
    let mut add=|text:&str| {
        for part in text.split(|c:char|c.is_control()||c=='\u{fffd}') {
            if part.chars().count()>=6&&part.chars().filter(|c|c.is_alphabetic()).count()>=3 {
                let part:String=part.chars().take(360).collect();
                if output.len()+part.len()<12000 {output.push_str(&part);output.push('\n');}
            }
        }
    };
    add(&String::from_utf8_lossy(bytes));
    // Both byte alignments: binary tables need not align UTF-16 strings at zero.
    for skip in 0..2 {
        let words=bytes[skip.min(bytes.len())..].chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect::<Vec<_>>();
        let text=String::from_utf16_lossy(&words);
        // Only accept contiguous Latin/common Chinese runs; arbitrary pairs of
        // random binary bytes otherwise look like Unicode text.
        let filtered:String=text.chars().map(|c|if c.is_ascii_graphic()||c==' '||('\u{4e00}'..='\u{9fff}').contains(&c){c}else{'\0'}).collect();
        add(&filtered);
    }
    output
}

pub(super) async fn material(path:&Path,prefix:&[u8],size:u64)->Option<(String,Value)> {
    let cap=256*1024_u64;
    let mut samples=vec![(0,prefix.to_vec())];
    if size>cap {
        let mut file=fs::File::open(path).await.ok()?;
        for offset in [size/2,size.saturating_sub(cap)] {
            file.seek(std::io::SeekFrom::Start(offset)).await.ok()?;
            let mut bytes=vec![0;cap.min(size-offset)as usize];
            file.read_exact(&mut bytes).await.ok()?;
            if !samples.iter().any(|(at,_)|*at==offset){samples.push((offset,bytes));}
        }
    }
    let mut text=String::new();
    let mut positions=Vec::new();
    for (offset,bytes) in samples {
        let extracted=strings(&bytes);
        positions.push(json!({"offset":offset,"sampleBytes":bytes.len(),"stringCharacters":extracted.chars().count()}));
        if !extracted.is_empty(){text.push_str(&format!("静态字符串样本（偏移{offset}；不是完整正文/运行结果）：\n{extracted}\n"));}
    }
    let magic=prefix.iter().take(32).map(|b|format!("{b:02x}")).collect::<String>();
    Some((text.chars().take(24000).collect(),json!({"tool":"bounded_resource_static_v1","magicHex":magic,"samples":positions,"structureValidated":false,"coverage":"bounded static byte/string samples only; no execution or decryption","encryptionConfirmed":false})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn extracts_real_ascii_and_utf16_without_running_code(){
        assert!(strings(b"\0vpn.example.test/config\0").contains("vpn.example.test/config"));
        let bytes="软件开发资源说明文档".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert!(strings(&bytes).contains("软件开发资源说明文档"));
    }
    #[tokio::test]async fn sampling_is_bounded_and_records_real_offsets(){
        let dir=super::super::TempDirectory(std::env::temp_dir().join(format!("rustpan-static-test-{}",crate::auth::random_hex(8))));
        fs::create_dir(&dir.0).await.unwrap();let path=dir.0.join("data");
        let mut bytes=vec![0;2*1024*1024];let end=bytes.len()-16;bytes[end..end+12].copy_from_slice(b"visible-tail");fs::write(&path,&bytes).await.unwrap();
        let (text,evidence)=material(&path,&bytes[..256*1024],bytes.len()as u64).await.unwrap();
        assert!(text.contains("visible-tail"));assert_eq!(evidence["samples"].as_array().unwrap().len(),3);assert_eq!(evidence["structureValidated"],false);
        assert!(evidence["samples"].as_array().unwrap().iter().all(|s|s["sampleBytes"].as_u64().unwrap()<=256*1024));
    }
}
