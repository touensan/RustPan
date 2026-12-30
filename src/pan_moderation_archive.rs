//! Bounded archive member inspection. Listings never substitute for media content.
use super::*;
use std::io::Write;
#[path="pan_moderation_archive_external.rs"] mod external;

// Real application archives can contain tens of thousands of small class and
// resource files. Keep the byte/depth/path limits, without rejecting ordinary
// JARs solely at ten thousand entries.
const MAX_ENTRIES:usize=100_000;
const MAX_EXPANDED:u64=1024*1024*1024;
const MAX_DEPTH:usize=3;
// Only signature prefixes stay resident; larger text samples are read one at a time.
const PREFIX_BYTES:usize=1024;
const ARCHIVE_SAMPLE_TARGET:usize=12;
// Successful member decisions remain valid: this upgrade changes extraction and
// detection of failed resources, not the actual AI content-review contract.
const POLICY_VERSION:&str="archive-content-v2-20261109";

pub(super) fn extension(ext:&str)->bool{
    ["zip","rar","7z","gz","tar","tgz","bz2","xz","unitypackage","docx","xlsx","pptx","jar","apk"].contains(&ext.to_ascii_lowercase().as_str())
}
pub(super) fn container(row:&FileAccess,inspection:&Inspection)->bool{
    (extension(&row.extension)&&!inspection.evidence.iter().any(|v|v["plainPeExecutable"]==true))||matches!(inspection.detected.as_str(),"zip"|"tar"|"rar"|"7z"|"gz"|"bz2"|"xz")
}
pub(super) async fn plain_pe(path:&FsPath)->bool{let path=path.to_path_buf();tokio::task::spawn_blocking(move||external::plain_pe(&path)).await.unwrap_or(false)}
pub(super) fn media_extension(ext:&str)->bool{
    ["mp4","webm","mov","m4v","mkv","avi","flv","wmv","mpeg","mpg","ts","mts","m2ts","3gp","3g2","mp3","wav","flac","m4a","aac","ogg","ogv","oga","opus","wma","aiff","aif","aifc","amr","ape","ac3","eac3","mka","silk","m3u","m3u8","mpd"].contains(&ext.to_ascii_lowercase().as_str())
}
pub(super) fn media_magic(bytes:&[u8])->bool{
    bytes.get(4..8)==Some(b"ftyp".as_slice())||bytes.starts_with(b"ID3")||bytes.starts_with(b"fLaC")||bytes.starts_with(b"OggS")
        ||bytes.starts_with(b"\x1aE\xdf\xa3")||bytes.starts_with(b"FLV")||bytes.starts_with(b"#!AMR")
        ||bytes.starts_with(b"#!SILK_V3")||bytes.starts_with(b"\x02#!SILK_V3")||bytes.starts_with(b"MAC ")
        ||bytes.starts_with(b"\x30\x26\xb2\x75\x8e\x66\xcf\x11")||bytes.starts_with(b"\0\0\x01\xba")||bytes.starts_with(b"\x0b\x77")
        ||(bytes.starts_with(b"RIFF")&&matches!(bytes.get(8..12),Some(b"WAVE"|b"AVI ")))
        ||(bytes.starts_with(b"FORM")&&matches!(bytes.get(8..12),Some(b"AIFF"|b"AIFC")))
        ||audio_frame_magic(bytes)
        ||(bytes.len()>376&&bytes[0]==0x47&&bytes[188]==0x47&&bytes[376]==0x47)
}
fn audio_frame_magic(bytes:&[u8])->bool{
    if bytes.len()<4||bytes[0]!=0xff{return false}
    let (b1,b2,b3)=(bytes[1],bytes[2],bytes[3]);
    let mpeg=b1&0xe0==0xe0&&(b1>>3)&3!=1&&(b1>>1)&3!=0&&b2>>4!=0&&b2>>4!=15&&(b2>>2)&3!=3&&b3&3!=2;
    let adts=b1&0xf6==0xf0&&(b2>>2)&15<=12;
    mpeg||adts
}
// .ts/.mts also name TypeScript sources. Actual readable source bytes take
// the text path; the caller still probes them before ruling out a media stream.
pub(super) fn text_transport_suffix(ext:&str,inspection:&Inspection)->bool{
    matches!(ext,"ts"|"mts")&&matches!(inspection.detected.as_str(),"text"|"script")&&!inspection.text.is_empty()
}
pub(super) fn playlist(bytes:&[u8],ext:&str)->bool{
    ["m3u","m3u8","mpd"].contains(&ext.to_ascii_lowercase().as_str())||bytes.starts_with(b"#EXTM3U")
        ||std::str::from_utf8(&bytes[..bytes.len().min(2048)]).is_ok_and(|s|s.contains("<MPD")||s.starts_with("ffconcat version"))
}

#[derive(Clone)]
struct Member {id:String,name:String,path:PathBuf,size:u64,digest:String,prefix:Vec<u8>,link:bool}
struct Prepared {_temporary:TempDirectory,digest:String,members:Vec<Member>,entries:usize,total:u64,nested:usize}
#[derive(Default,Clone)]
struct Bounds {entries:usize,total:u64,nested:usize}

// Finder metadata with an empty resource fork is not the sibling image.
// Validate the physical entry table; retain its strings as static evidence.
fn apple_double_metadata(bytes:&[u8],size:u64)->bool{
    if bytes.len()as u64!=size||bytes.len()<26||bytes.get(..8)!=Some(b"\x00\x05\x16\x07\x00\x02\x00\x00"){return false}
    let count=u16::from_be_bytes([bytes[24],bytes[25]])as usize;
    if count==0||count>16||26+count*12>bytes.len(){return false}
    let mut finder=false;
    for n in 0..count{let at=26+n*12;let number=|p|u32::from_be_bytes(bytes[p..p+4].try_into().unwrap())as usize;let id=number(at);let start=number(at+4);let length=number(at+8);
        if start<26+count*12||start.checked_add(length).is_none_or(|end|end>bytes.len()){return false}
        match id{2 if length==0=>{},9 if length>=32=>finder=true,_=>return false}
    }finder
}
fn extension_of(name:&str)->String{
    name.rsplit(['/', '\\']).next().unwrap_or(name).rsplit_once('.').map(|(_,ext)|ext.to_ascii_lowercase()).unwrap_or_default()
}
// A parent component can be legitimate in an in-bundle link. Resolve depth
// lexically against its containing directory without creating or following it.
fn escapes_root(path:&str,mut depth:usize)->bool{
    if path.starts_with(['/', '\\']) || path.as_bytes().get(0..2).is_some_and(|v|v[0].is_ascii_alphabetic()&&v[1]==b':'){return true}
    for part in path.split(['/', '\\']){
        match part{""|"."=>{}, ".." if depth==0=>return true, ".."=>depth-=1, _=>depth+=1}
    }
    false
}
fn escaped_link(name:&str,target:&str)->bool{
    let mut depth=0usize;
    if let Some((parent,_))=name.rsplit_once(['/', '\\']){
        for part in parent.split(['/', '\\']){
            match part{""|"."=>{}, ".."=>depth=depth.saturating_sub(1), _=>depth+=1}
        }
    }
    escapes_root(target,depth)
}
fn safe_entry(name:&str,mode:Option<u32>)->bool{
    !name.is_empty()&&!name.starts_with(['/', '\\'])&&!name.contains('\0')&&!name.contains(':')
        &&!name.split(['/', '\\']).any(|part|part=="..")
        &&mode.is_none_or(|mode|matches!(mode&0o170000,0|0o100000|0o040000))
}
fn sha_file(path:&FsPath)->std::result::Result<String,String>{
    let mut input=std::fs::File::open(path).map_err(|_|"archive_read_failed")?;
    let mut sha=Sha256::new();let mut buffer=[0u8;64*1024];
    loop{let n=input.read(&mut buffer).map_err(|_|"archive_read_failed")?;if n==0{break}sha.update(&buffer[..n]);}
    Ok(hex::encode(sha.finalize()))
}
fn validate_directory(path:&FsPath,remaining:usize)->std::result::Result<(),String>{
    let mut input=std::fs::File::open(path).map_err(|_|"archive_read_failed")?;let size=input.metadata().map_err(|_|"archive_read_failed")?.len();
    let tail_size=size.min(65_557);input.seek(SeekFrom::End(-(tail_size as i64))).map_err(|_|"archive_read_failed")?;
    let mut tail=Vec::new();input.read_to_end(&mut tail).map_err(|_|"archive_read_failed")?;
    let at=(0..tail.len().saturating_sub(21)).rev().find(|&at|tail.get(at..at+4)==Some(b"PK\x05\x06".as_slice())&&at+22+u16::from_le_bytes([tail[at+20],tail[at+21]])as usize==tail.len()).ok_or("archive_invalid_directory")?;
    let u16_at=|n|u16::from_le_bytes([tail[at+n],tail[at+n+1]]);
    let u32_at=|n|u32::from_le_bytes([tail[at+n],tail[at+n+1],tail[at+n+2],tail[at+n+3]]);
    if u16_at(4)!=0||u16_at(6)!=0||u16_at(8)!=u16_at(10){return Err("archive_compression_unsupported".into())}
    if u16_at(10)==u16::MAX||u16_at(10)as usize>remaining||u32_at(12)>8*1024*1024||u32_at(16)==u32::MAX{return Err("archive_entry_limit".into())}
    if u32_at(16)as u64+u32_at(12)as u64>size-tail_size+at as u64{return Err("archive_invalid_directory".into())}
    Ok(())
}
fn append_member(member:Member,root:&FsPath,depth:usize,bounds:&mut Bounds,members:&mut Vec<Member>)->std::result::Result<(),String>{
    if member.link{members.push(member);return Ok(())}
    let detected=classify(&member.name,&extension_of(&member.name),&member.prefix).detected;
    if matches!(detected.as_str(),"zip"|"tar"){
        bounds.nested+=1;
        if detected=="zip"{unpack_zip_fallback(&member.path,root,&member.name,&member.id,depth+1,bounds,members)?;}
        else{unpack_tar(&member.path,root,&member.name,&member.id,depth+1,bounds,members)?;}
        std::fs::remove_file(member.path).map_err(|_|"archive_workspace_unavailable")?;
    }else if detected=="gz"{
        if depth>=MAX_DEPTH{return Err("archive_depth_limit".into())}
        bounds.entries+=1;bounds.nested+=1;if bounds.entries>MAX_ENTRIES{return Err("archive_entry_limit".into())}
        let input=std::fs::File::open(&member.path).map_err(|_|"archive_read_failed")?;
        let mut input=flate2::read::MultiGzDecoder::new(input);
        let id=hex::encode(Sha256::digest(format!("{}\0gzip",member.id)));let output=root.join(&id);
        let mut destination=std::fs::OpenOptions::new().create_new(true).write(true).open(&output).map_err(|_|"archive_workspace_unavailable")?;
        let mut count=0u64;let mut sha=Sha256::new();let mut prefix=Vec::new();let mut buffer=[0u8;64*1024];
        loop{
            let n=input.read(&mut buffer).map_err(|_|"archive_checksum_failed")?;if n==0{break}
            count+=n as u64;if count>MAX_EXPANDED.saturating_sub(bounds.total)||count/member.size.max(1)>1000{return Err("archive_expansion_limit".into())}
            destination.write_all(&buffer[..n]).map_err(|_|"archive_workspace_unavailable")?;sha.update(&buffer[..n]);let cap=PREFIX_BYTES.saturating_sub(prefix.len()).min(n);prefix.extend_from_slice(&buffer[..cap]);
        }
        drop(destination);bounds.total+=count;let digest=hex::encode(sha.finalize());
        let name=if member.name.to_ascii_lowercase().ends_with(".gz"){member.name[..member.name.len()-3].to_owned()}else{format!("{} [解压内容]",member.name)};
        append_member(Member{id,name,path:output,size:count,digest,prefix,link:false},root,depth+1,bounds,members)?;
        std::fs::remove_file(member.path).map_err(|_|"archive_workspace_unavailable")?;
    }else if matches!(detected.as_str(),"rar"|"7z"|"bz2"|"xz"){
        bounds.nested+=1;external::unpack(&member.path,root,&member.name,&member.id,depth+1,bounds,members)?;
        std::fs::remove_file(member.path).map_err(|_|"archive_workspace_unavailable")?;
    }else if member.prefix.get(257..262)==Some(b"ustar".as_slice()){
        return Err("archive_nested_format_unsupported".into())
    }else{members.push(member);}
    Ok(())
}
fn unpack_zip_fallback(path:&FsPath,root:&FsPath,chain:&str,key:&str,depth:usize,bounds:&mut Bounds,members:&mut Vec<Member>)->std::result::Result<(),String>{
    let before=bounds.clone();let completed=members.len();
    match unpack_zip(path,root,chain,key,depth,bounds,members){
        Ok(())=>Ok(()),
        Err(code) if matches!(code.as_str(),"archive_member_unreadable"|"archive_compression_unsupported")=>{*bounds=before;members.truncate(completed);external::unpack(path,root,chain,key,depth,bounds,members)},
        Err(code)=>Err(code),
    }
}
fn unpack_zip(path:&FsPath,root:&FsPath,chain:&str,chain_key:&str,depth:usize,bounds:&mut Bounds,members:&mut Vec<Member>)->std::result::Result<(),String>{
    if depth>MAX_DEPTH{return Err("archive_depth_limit".into())}
    validate_directory(path,MAX_ENTRIES.saturating_sub(bounds.entries))?;
    let file=std::fs::File::open(path).map_err(|_|"archive_read_failed")?;
    let mut archive=zip::ZipArchive::new(file).map_err(|_|"archive_invalid_directory")?;
    if archive.len()>MAX_ENTRIES.saturating_sub(bounds.entries){return Err("archive_entry_limit".into())}
    // Some Java packagers emit rooted resource names and all-one directory
    // permission bits. Only a verified nested JAR manifest enables this naming
    // compatibility; all bodies still go to generated hashes, never these paths.
    let java_jar=chain.to_ascii_lowercase().ends_with(".jar")&&archive.by_name("META-INF/MANIFEST.MF").ok().is_some_and(|mut entry|{let mut body=Vec::new();entry.by_ref().take(16384).read_to_end(&mut body).is_ok()&&body.starts_with(b"Manifest-Version:")});
    bounds.entries+=archive.len();
    for index in 0..archive.len(){
        let raw=archive.by_index_raw(index).map_err(|_|"archive_member_unreadable")?;
        if raw.encrypted(){return Err("archive_encrypted_content_unreadable".into())}
        let name=raw.name().to_owned();let size=raw.size();let compressed=raw.compressed_size();let link=raw.unix_mode().is_some_and(|m|m&0o170000==0o120000);
        let directory=raw.is_dir()&&!link;let compatible_name=if java_jar{name.trim_start_matches('/')}else{name.as_str()};
        if directory&&size!=0{return Err("archive_size_mismatch".into())}
        if java_jar&&compatible_name.is_empty()&&directory&&size==0{continue}
        if escapes_root(compatible_name,0){return Err("archive_path_escape".into())}
        if !safe_entry(compatible_name,if link||(java_jar&&directory&&size==0){None}else{raw.unix_mode()})||(!java_jar&&raw.enclosed_name().is_none())||(link&&size>4096){return Err("archive_unsafe_path".into())}
        drop(raw);
        if directory{continue}
        if size>MAX_EXPANDED.saturating_sub(bounds.total)||size/compressed.max(1)>1000{return Err("archive_expansion_limit".into())}
        bounds.total+=size;
        let id=hex::encode(Sha256::digest(format!("{chain_key}\0{index}\0{name}")));
        let output=root.join(&id);let mut destination=std::fs::OpenOptions::new().create_new(true).write(true).open(&output).map_err(|_|"archive_workspace_unavailable")?;
        let mut entry=archive.by_index(index).map_err(|_|"archive_compression_unsupported")?;
        let mut sha=Sha256::new();let mut count=0u64;let mut prefix=Vec::new();let mut buffer=[0u8;64*1024];
        loop{
            let n=entry.read(&mut buffer).map_err(|_|"archive_checksum_failed")?;if n==0{break}
            count=count.checked_add(n as u64).ok_or("archive_expansion_limit")?;
            if count>size{return Err("archive_size_mismatch".into())}
            sha.update(&buffer[..n]);destination.write_all(&buffer[..n]).map_err(|_|"archive_workspace_unavailable")?;
            let cap=PREFIX_BYTES.saturating_sub(prefix.len()).min(n);prefix.extend_from_slice(&buffer[..cap]);
        }
        drop(destination);
        if count!=size{return Err("archive_size_mismatch".into())}
        if link{
            let target=std::fs::read(&output).map_err(|_|"archive_read_failed")?;
            if escaped_link(compatible_name,&String::from_utf8_lossy(&target)){return Err("archive_path_escape".into())}
        }
        let digest=hex::encode(sha.finalize());let full_name=if chain.is_empty(){name}else{format!("{chain}/{name}")};
        append_member(Member{id,name:full_name,path:output,size,digest,prefix,link},root,depth,bounds,members)?;
    }
    Ok(())
}
fn prepare(path:PathBuf,root:PathBuf)->std::result::Result<Prepared,String>{
    std::fs::create_dir_all(&root).map_err(|_|"archive_workspace_unavailable")?;
    let temporary=TempDirectory(root.clone());let digest=sha_file(&path)?;
    let mut bounds=Bounds::default();let mut members=Vec::new();
    let mut prefix=vec![0;PREFIX_BYTES];let n=std::fs::File::open(&path).map_err(|_|"archive_read_failed")?.read(&mut prefix).map_err(|_|"archive_read_failed")?;prefix.truncate(n);
    match classify("","",&prefix).detected.as_str(){
        "zip"=>unpack_zip_fallback(&path,&root,"","",0,&mut bounds,&mut members)?,
        "7z"|"rar"|"bz2"|"xz"|"exe"=>external::unpack(&path,&root,"","",0,&mut bounds,&mut members)?,
        "tar"=>unpack_tar(&path,&root,"","",0,&mut bounds,&mut members)?,
        "gz"=>append_member(Member{id:"root-gzip".into(),name:"archive.gz".into(),size:std::fs::metadata(&path).map_err(|_|"archive_read_failed")?.len(),digest:digest.clone(),prefix,path:copy_root(&path,&root)?,link:false},&root,0,&mut bounds,&mut members)?,
        _=>return Err("archive_format_unsupported".into()),
    }
    Ok(Prepared{_temporary:temporary,digest,members,entries:bounds.entries,total:bounds.total,nested:bounds.nested})
}
fn copy_root(path:&FsPath,root:&FsPath)->std::result::Result<PathBuf,String>{
    let output=root.join("root-input");std::fs::copy(path,&output).map_err(|_|"archive_workspace_unavailable")?;Ok(output)
}
// Preflight physical headers before the library interprets GNU/PAX metadata.
// This bounds metadata allocations as well as ordinary entry bodies.
fn preflight_tar(path:&FsPath)->std::result::Result<(),String>{
    let mut input=std::fs::File::open(path).map_err(|_|"archive_read_failed")?;let length=input.metadata().map_err(|_|"archive_read_failed")?.len();
    let mut offset=0u64;let mut entries=0usize;let mut metadata=0u64;
    loop{
        let mut block=[0u8;512];input.read_exact(&mut block).map_err(|_|"archive_invalid_directory")?;offset+=512;
        if block.iter().all(|v|*v==0){
            // Require two terminators and zero padding; do not silently discard
            // concatenated archives or uninspected trailing payloads.
            let mut second=[0u8;512];input.read_exact(&mut second).map_err(|_|"archive_invalid_directory")?;
            if second.iter().any(|v|*v!=0){return Err("archive_invalid_directory".into())}
            let mut buffer=[0u8;65536];loop{let n=input.read(&mut buffer).map_err(|_|"archive_read_failed")?;if n==0{break}if buffer[..n].iter().any(|v|*v!=0){return Err("archive_invalid_directory".into())}}
            return Ok(())
        }
        entries+=1;if entries>MAX_ENTRIES{return Err("archive_entry_limit".into())}
        let header=tar::Header::from_byte_slice(&block);let expected=header.cksum().map_err(|_|"archive_checksum_failed")?;
        let actual:u32=block.iter().enumerate().map(|(i,b)|if (148..156).contains(&i){32}else{u32::from(*b)}).sum();
        if expected!=actual{return Err("archive_checksum_failed".into())}
        let size=header.entry_size().map_err(|_|"archive_invalid_directory")?;
        match header.entry_type().as_byte(){
            b'0'|0|b'5'=>{},
            b'1'|b'2'=>{
                let name=header.path_bytes();
                if escapes_root(&String::from_utf8_lossy(&name),0){return Err("archive_path_escape".into())}
                if let Some(target)=header.link_name_bytes(){
                    let target=String::from_utf8_lossy(&target);
                    let escape=if header.entry_type().is_hard_link(){escapes_root(&target,0)}else{escaped_link(&String::from_utf8_lossy(&name),&target)};
                    if escape{return Err("archive_path_escape".into())}
                }
                return Err("archive_unsafe_path".into())
            },
            b'x'|b'g'|b'L'=>{metadata=metadata.saturating_add(size);if size>65536||metadata>8*1024*1024{return Err("archive_entry_limit".into())}},
            _=>return Err("archive_unsafe_path".into()),
        }
        if size>MAX_EXPANDED{return Err("archive_expansion_limit".into())}
        let padded=size.checked_add(511).ok_or("archive_expansion_limit")?/512*512;
        offset=offset.checked_add(padded).ok_or("archive_expansion_limit")?;if offset>length{return Err("archive_size_mismatch".into())}
        input.seek(SeekFrom::Start(offset)).map_err(|_|"archive_read_failed")?;
    }
}
fn unpack_tar(path:&FsPath,root:&FsPath,chain:&str,chain_key:&str,depth:usize,bounds:&mut Bounds,members:&mut Vec<Member>)->std::result::Result<(),String>{
    if depth>MAX_DEPTH{return Err("archive_depth_limit".into())}preflight_tar(path)?;
    let file=std::fs::File::open(path).map_err(|_|"archive_read_failed")?;let mut archive=tar::Archive::new(file);
    for (index,entry) in archive.entries().map_err(|_|"archive_invalid_directory")?.enumerate(){
        let mut entry=entry.map_err(|_|"archive_invalid_directory")?;bounds.entries+=1;if bounds.entries>MAX_ENTRIES{return Err("archive_entry_limit".into())}
        let bytes=entry.path_bytes();let name=std::str::from_utf8(&bytes).map_err(|_|"archive_unsafe_path")?.to_owned();
        if escapes_root(&name,0){return Err("archive_path_escape".into())}
        let kind=entry.header().entry_type();if !safe_entry(&name,None)||(!kind.is_file()&&!kind.is_dir()){return Err("archive_unsafe_path".into())}
        if kind.is_dir(){continue}let size=entry.size();if size>MAX_EXPANDED.saturating_sub(bounds.total){return Err("archive_expansion_limit".into())}bounds.total+=size;
        let id=hex::encode(Sha256::digest(format!("{chain_key}\0{index}\0{name}")));let output=root.join(&id);
        let mut destination=std::fs::OpenOptions::new().create_new(true).write(true).open(&output).map_err(|_|"archive_workspace_unavailable")?;
        let mut sha=Sha256::new();let mut prefix=Vec::new();let mut count=0u64;let mut buffer=[0u8;65536];
        loop{let n=entry.read(&mut buffer).map_err(|_|"archive_read_failed")?;if n==0{break}count+=n as u64;if count>size{return Err("archive_size_mismatch".into())}destination.write_all(&buffer[..n]).map_err(|_|"archive_workspace_unavailable")?;sha.update(&buffer[..n]);let cap=PREFIX_BYTES.saturating_sub(prefix.len()).min(n);prefix.extend_from_slice(&buffer[..cap]);}
        drop(destination);if count!=size{return Err("archive_size_mismatch".into())}
        let name=if chain.is_empty(){name}else{format!("{chain}/{name}")};append_member(Member{id,name,path:output,size,digest:hex::encode(sha.finalize()),prefix,link:false},root,depth,bounds,members)?;
    }
    Ok(())
}
fn member_row(parent:&FileAccess,member:&Member)->FileAccess{
    FileAccess{file_id:parent.file_id.clone(),user_id:parent.user_id,principal:parent.principal.clone(),object_id:parent.object_id,
        name:short(&member.name,180),extension:extension_of(&member.name),byte_size:member.size as i64,visibility:parent.visibility.clone(),
        security_status:"pending".into(),sha256:Some(member.digest.clone()),md5:String::new(),storage_pool:parent.storage_pool.clone(),
        upload_ip:None,upload_ip_location:String::new(),object_path:String::new(),deleted_at:None,created_at:parent.created_at,updated_at:parent.updated_at}
}
// Native-size app icons and small resource images can share a sheet. Larger,
// animated, unsupported or undecodable images retain the individual decoder.
// Audio/video are never put on these sheets or sampled out of the member list.
fn group_small_images(images:Vec<Member>,root:PathBuf)->std::result::Result<(Vec<Member>,HashMap<String,Vec<Value>>,Option<Member>),String>{
    use font8x8::UnicodeFonts;
    let mut output=Vec::new();let mut layouts=HashMap::new();let mut batch=Vec::new();
    fn flush(batch:&mut Vec<(Member,image::RgbaImage)>,root:&FsPath,output:&mut Vec<Member>,layouts:&mut HashMap<String,Vec<Value>>)->std::result::Result<(),String>{
        if batch.is_empty(){return Ok(())}
        if batch.len()==1&&batch[0].1.width().max(batch[0].1.height())>64{output.push(batch.pop().unwrap().0);return Ok(())}
        let rows=(batch.len()as u32).div_ceil(6);let mut sheet=image::RgbaImage::from_pixel(6*256,rows*266,image::Rgba([190,190,190,255]));let mut layout=Vec::new();
        for (index,(member,image)) in batch.iter().enumerate(){
            let x=(index as u32%6)*256;let y=(index as u32/6)*266;
            let pixel_scale=if image.width().max(image.height())<=64{(176/image.width().max(image.height()).max(1)).clamp(1,8)}else{1};
            if pixel_scale>1{let magnified=image::imageops::resize(image,image.width()*pixel_scale,image.height()*pixel_scale,image::imageops::FilterType::Nearest);image::imageops::overlay(&mut sheet,&magnified,i64::from(x+256-magnified.width()),i64::from(y+(256-magnified.height())/2));image::imageops::overlay(&mut sheet,image,i64::from(x+2),i64::from(y+2));}
            else{image::imageops::overlay(&mut sheet,image,i64::from(x+(256-image.width())/2),i64::from(y+(256-image.height())/2));}
            for ch_x in 0..256{for ch_y in 256..266{sheet.put_pixel(x+ch_x,y+ch_y,image::Rgba([245,245,245,255]));}}
            for (digit,ch) in (index+1).to_string().chars().enumerate(){if let Some(glyph)=font8x8::BASIC_FONTS.get(ch){for (gy,bits) in glyph.iter().enumerate(){for gx in 0..8{if bits&(1<<gx)!=0{sheet.put_pixel(x+2+digit as u32*9+gx,y+257+gy as u32,image::Rgba([0,0,0,255]));}}}}}
            layout.push(json!({"tile":index+1,"name":short(&member.name,200),"sha256":member.digest,"width":image.width(),"height":image.height(),"nativeResolutionPreserved":true,"nearestPixelScale":pixel_scale}));
        }
        let rgb=image::DynamicImage::ImageRgba8(sheet).to_rgb8();let mut bytes=Vec::new();
        for quality in [78,60,45]{bytes.clear();image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes,quality).encode_image(&rgb).map_err(|_|"archive_image_sheet_failed")?;if bytes.len()<=MAX_AI_IMAGE_BYTES as usize{break}}
        if bytes.len()>MAX_AI_IMAGE_BYTES as usize{return Err("archive_image_sheet_limit".into())}
        let digest=hex::encode(Sha256::digest(&bytes));let ids=batch.iter().map(|(m,_)|m.id.as_str()).collect::<Vec<_>>().join("\0");let id=hex::encode(Sha256::digest(format!("sheet\0{ids}\0{digest}")));let path=root.join(format!("sheet-{id}.jpg"));
        std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|_|"archive_workspace_unavailable")?.write_all(&bytes).map_err(|_|"archive_workspace_unavailable")?;
        let member=Member{id:id.clone(),name:format!("资源图片组（{}张，按图格编号检查）.jpg",batch.len()),path,size:bytes.len()as u64,digest,prefix:bytes[..bytes.len().min(PREFIX_BYTES)].to_vec(),link:false};
        layouts.insert(id,layout);output.push(member);batch.clear();Ok(())
    }
    for member in images{
        let image=if member.size<=2*1024*1024{
            let bytes=std::fs::read(&member.path).map_err(|_|"archive_read_failed")?;
            let animated=bytes.starts_with(b"GIF87a")||bytes.starts_with(b"GIF89a")
                ||bytes.windows(4).any(|v|v==b"acTL")||review_images::animated_webp(&bytes);
            if review_images::pvr_rgba8(&bytes){None}else if review_images::pvr_header(&bytes){review_images::pvr_image(&bytes).filter(|image|image.width().max(image.height())<=256)}else if animated{None}else{
                image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok().and_then(|mut reader|{
                    let mut limits=image::Limits::default();limits.max_image_width=Some(256);limits.max_image_height=Some(256);limits.max_alloc=Some(4*1024*1024);reader.limits(limits);reader.decode().ok().map(|v|v.to_rgba8())
                })
            }
        }else{None};
        if let Some(image)=image{
            if local_review::qr_enabled() && qr::contains_qr(&image){return Ok((output,layouts,Some(member)));}
            batch.push((member,image));if batch.len()==36{flush(&mut batch,&root,&mut output,&mut layouts)?;}
        }else{output.push(member);}
    }
    flush(&mut batch,&root,&mut output,&mut layouts)?;Ok((output,layouts,None))
}
fn policy_digest(config:&Value,rules:&[Rule])->String{
    hex::encode(Sha256::digest(format!("{POLICY_VERSION}\0{}\0{config}\0{}",include_str!("pan_moderation_policy.txt"),serde_json::to_string(rules).unwrap_or_default())))
}
fn completed(decision:&Decision)->bool{
    let evidence=decision.evidence.as_array();
    let observed_icon_policy=decision.source=="policy"&&useful_media_description(&decision.reason)
        &&evidence.is_some_and(|v|v.iter().any(|e|e["imageContactSheet"]==true&&e["members"].as_array().is_some_and(|m|!m.is_empty())))
        &&evidence.is_some_and(|v|v.iter().any(|e|e["modelDecision"]["evidenceKind"]=="image"));
    let observed_resource=decision.source=="policy"&&useful_media_description(&decision.reason)
        &&evidence.is_some_and(|items| {
            items.iter().any(|e|matches!(e["resourceImageFormat"].as_str(),Some("pvr_v3_etc"|"pvr_v3_rgba8"))||e["imageAnimation"]==true)
                &&items.iter().any(|e| e["modelDecision"]["evidenceKind"]=="image"
                    &&matches!(e["modelDecision"]["status"].as_str(),Some("safe"|"normal"|"approved")))
                &&!items.iter().any(|e|e["mandatoryInsufficient"]==true)
        });
    decision.status=="blocked"||(!decision.retry&&decision.status=="normal"&&(decision.source=="ai"||observed_icon_policy||observed_resource)&&!evidence.into_iter().flatten().any(|e|e["audioTranscript"]==true&&e["audioSoundObservedVersion"]!=2))
}
async fn store(app:&App,parent:&FileAccess,object:&str,id:&str,policy:&str,decision:&Decision)->Result<()>{
    let value=serde_json::to_string(decision).map_err(|_|AppError::bad("压缩包检测进度保存失败"))?;
    if value.len()>1024*1024{return Err(AppError::bad("压缩包成员证据超过保存上限"))}
    sqlx::query("INSERT INTO pan_archive_member_reviews(file_id,object_digest,member_id,policy_digest,status,decision_json) VALUES(?,?,?,?,?,?) ON DUPLICATE KEY UPDATE status=VALUES(status),decision_json=VALUES(decision_json),checked_at=CURRENT_TIMESTAMP(6)")
        .bind(&parent.file_id).bind(object).bind(id).bind(policy).bind(&decision.status).bind(value).execute(&app.pool).await?;Ok(())
}
fn blocked_member(mut decision:Decision,member:&Member,mut inspection:Inspection)->Decision{
    inspection.evidence.push(json!({"archiveMemberViolation":{"member":short(&member.name,300),"sha256":member.digest,"decision":decision.evidence}}));
    decision.reason=short(&format!("压缩包内文件“{}”未通过检测：{}",short(&member.name,100),decision.reason),900);
    decision.evidence=json!(inspection.evidence);decision
}

pub(super) fn inspect<'a>(app:&'a App,parent:&'a FileAccess,rules:&'a [Rule],path:&'a FsPath,mut inspection:Inspection)->std::pin::Pin<Box<dyn std::future::Future<Output=Result<Decision>>+Send+'a>>{Box::pin(async move{
    // Self-extracting archives have an MZ stub. Read their members with the
    // bounded decoder; never execute the stub or trust the declared suffix.
    if !matches!(inspection.detected.as_str(),"zip"|"tar"|"gz"|"7z"|"rar"|"bz2"|"xz"|"exe"){
        return Ok(manual("archive_format_unsupported：此压缩格式尚不能完成内部内容检测，文件保持受限",json!(inspection.evidence),true))
    }
    if pan_files::available_disk_bytes(pan_files::data_root()).await?<(MAX_EXPANDED+20*1024*1024*1024)as i64{
        return Ok(manual("检测暂存空间繁忙，等待资源释放后复检",json!(inspection.evidence),true))
    }
    let root=pan_files::data_root().join("moderation").join(auth::random_hex(16));let path=path.to_path_buf();
    let source=path.clone();
    let prepared=match tokio::task::spawn_blocking(move||prepare(source,root)).await{
        Ok(Ok(value))=>value,
        Ok(Err(code))=>{
            inspection.evidence.push(json!({"archiveError":code}));
            if code.contains("archive_encrypted"){return Ok(encrypted_decision(json!(inspection.evidence)))}
            if code=="archive_path_escape"{
                return Ok(Decision{status:"blocked".into(),source:"rule".into(),provider:String::new(),risk:1.0,
                    reason:"压缩包中检测到指向解压目录之外的路径。".into(),evidence:json!(inspection.evidence),retry:false})
            }
            if requires_repair(&code){
                // Only inspect a bounded physical sample. Stop before extraction on an unsafe entry.
                let mut prefix=vec![];
                fs::File::open(&path).await.map_err(|_|AppError::bad("归档读取失败"))?.take(4096).read_to_end(&mut prefix).await.map_err(|_|AppError::bad("归档读取失败"))?;
                if let Some((text,facts))=resource::material(&path,&prefix,parent.byte_size as u64).await{
                    inspection.text=text;inspection.evidence.push(facts);
                }
                inspection.evidence.push(json!({"mandatoryInsufficient":true,"archiveExtractionComplete":false}));
                let config=crate::pan_accounts::integration_config(app,"ai").await?;
                return provider_decision(&config,parent,inspection).await;
            }
            return Ok(manual(&format!("压缩包内容检测未完成：{code}"),json!(inspection.evidence),true))
        },
        Err(_)=>return Ok(manual("压缩包内容检测任务失败，等待自动复检",json!(inspection.evidence),true)),
    };
    inspection.evidence.push(json!({"archive":"archive_content_v3","completeDirectoryChecked":true,"entries":prepared.entries,"leafFiles":prepared.members.len(),"nestedArchives":prepared.nested,"totalUncompressedBytes":prepared.total,"allEntryBodiesValidated":true,"contentInspection":"member_signatures_integrity_text_images_and_media"}));
    let config=crate::pan_accounts::integration_config(app,"ai").await?;let policy=policy_digest(&config,rules);
    let cached:Vec<(String,String,NaiveDateTime)>=sqlx::query_as("SELECT member_id,status,checked_at FROM pan_archive_member_reviews WHERE file_id=? AND object_digest=? AND policy_digest=?")
        .bind(&parent.file_id).bind(&prepared.digest).bind(&policy).fetch_all(&app.pool).await?;
    let cached:HashMap<_,_>=cached.into_iter().map(|(id,status,at)|(id,(status,at))).collect();
    let mut media=Vec::new();let mut images=Vec::new();let mut textures=Vec::new();let mut samples=Vec::new();let mut text=String::new();let mut summaries=Vec::new();let mut pending=0usize;let mut inspected=0usize;let mut sampled_files=0usize;
    for member in &prepared.members{
        let row=member_row(parent,member);
        if let Some(decision)=rule_decision(rules,&row,"",false){return Ok(blocked_member(decision,member,inspection))}
        let mut prefix=Vec::new();fs::File::open(&member.path).await.map_err(|_|AppError::bad("压缩包成员读取失败"))?.take(64*1024).read_to_end(&mut prefix).await.map_err(|_|AppError::bad("压缩包成员读取失败"))?;
        if member.link{
            if prefix.contains(&0){return Ok(manual("ZIP符号链接元数据无效",json!({"archiveError":"archive_invalid_link_metadata"}),true))}
            let target=String::from_utf8_lossy(&prefix);let observed=format!("\n已读取ZIP符号链接元数据（未跟随、未创建链接）：{}；目标：{}\n",short(&member.name,200),short(&target,4096));
            if let Some(decision)=rule_decision(rules,&row,&observed,true){return Ok(blocked_member(decision,member,inspection))}
            if text.chars().count()<MAX_TEXT_BYTES{text.push_str(&short(&observed,MAX_TEXT_BYTES.saturating_sub(text.chars().count())));}continue
        }
        if encrypted_container(&prefix){return Ok(blocked_member(encrypted_decision(json!({"encryptedContainerHeader":true})),member,inspection))}
        let mut item=classify(&member.name,&row.extension,&prefix);
        let finder_metadata=apple_double_metadata(&prefix,member.size);if finder_metadata{item.detected="appledouble_metadata".into();}
        let candidates=crate::pan_preview::candidates(&prefix,member.size>prefix.len()as u64);
        if let Some(candidate)=candidates.first(){item.text=short(&candidate.text,12000);}
        if let Some(decision)=rule_decision(rules,&row,&item.text,true){return Ok(blocked_member(decision,member,inspection))}
        if item.detected=="pvr"{ textures.push(member.clone()); continue; }
        let image=matches!(item.detected.as_str(),"jpeg"|"png"|"webp"|"gif"|"avif"|"bmp"|"tiff"|"psd"|"ico");
        let declared_image=!finder_metadata&&["jpg","jpeg","png","webp","gif","avif","bmp","tif","tiff","psd","ico"].contains(&row.extension.as_str());
        let text_transport=text_transport_suffix(&row.extension,&item);
        let known_media=(media_extension(&row.extension)&&!text_transport)||media_magic(&prefix)||playlist(&prefix,&row.extension);
        // Probe unknown binary members too: a renamed media file must not bypass review.
        let probed=if !known_media&&!image&&!declared_image&&(item.detected=="unknown"||text_transport)&&member.size>0{
            media_stream_info(&member.path).await.ok().is_some_and(|v|credible_media_probe(&v))
        }else{false};
        if (image||declared_image)&&!media_extension(&row.extension){images.push(member.clone());continue}
        if known_media||probed{
            media.push(member.clone());
            continue
        }
        if samples.len()<100{samples.push(json!({"name":short(&member.name,200),"bytes":member.size,"type":item.detected,"sha256":member.digest,"prefixHex":hex::encode(&member.prefix[..member.prefix.len().min(32)])}));}
        let mut material=item.text;
        if material.is_empty()&&text.len()<MAX_TEXT_BYTES{if let Some((value,_))=binary_material(&member.path,&prefix).await{material=value;}}
        if text.chars().count()<MAX_TEXT_BYTES{let remaining=MAX_TEXT_BYTES.saturating_sub(text.chars().count());text.push_str(&short(&format!("\n成员：{}；类型：{}；大小：{}\n{}\n",short(&member.name,200),item.detected,member.size,short(&material,12000)),remaining));}
    }
    let stream_count=media.len();let image_count=images.len()+textures.len();let image_root=prepared._temporary.0.clone();
    let (image_members,layouts,qr_member)=match tokio::task::spawn_blocking(move||{
        let (mut members,mut layouts,qr_member)=group_small_images(images,image_root.clone())?;
        if qr_member.is_some(){return Ok((members,layouts,qr_member));}
        let (texture_members,texture_layouts,qr_member)=group_small_images(textures,image_root)?;
        members.extend(texture_members);
        layouts.extend(texture_layouts);
        Ok::<_,String>((members,layouts,qr_member))
    }).await{
        Ok(Ok(value))=>value,
        _=>return Ok(manual("压缩包内容检测中：图片处理未完成，保持受限并自动复检",json!(inspection.evidence),true)),
    };
    if let Some(member)=qr_member{return Ok(blocked_member(qr_decision(Vec::new(),"archive_image"),&member,inspection));}
    let single_images=image_members.iter().filter(|member|!layouts.contains_key(&member.id))
        .map(|member|member.id.clone()).collect::<std::collections::HashSet<_>>();
    let total_media=media.len()+image_members.len();
    media.extend(image_members);
    inspection.evidence.push(json!({"archiveAudioVideoFiles":stream_count,"archiveImageFiles":image_count,"imageReviewGroups":layouts.len(),"smallImageStrategy":"native_resolution_grouped_up_to_36; larger_or_animated_files_individual"}));
    // Successful work survives a timeout. Unattempted/oldest failed members run first.
    // Spread fresh samples over the archive instead of consuming adjacent animation frames first.
    // Inspect cached blocks first even when the time budget has elapsed.
    let member_deadline=tokio::time::Instant::now()+Duration::from_secs(100);
    let mut new_reviews=0;
    let media_stride=stream_count.div_ceil(ARCHIVE_SAMPLE_TARGET).max(1);
    let image_stride=(total_media-stream_count).div_ceil(ARCHIVE_SAMPLE_TARGET).max(1);
    let mut ordered:Vec<_>=media.into_iter().enumerate().collect();
    ordered.sort_by_key(|(index,m)|{
        let saved=cached.get(&m.id);
        let (position,stride)=if *index<stream_count{(*index,media_stride)}else{(*index-stream_count,image_stride)};
        (saved.is_none_or(|(status,_)|status!="blocked"),saved.map(|(_,at)|*at),position%stride,position/stride,*index)
    });
    for (_,member) in ordered{
        let cached_decision=if cached.get(&member.id).is_some_and(|(status,_)|matches!(status.as_str(),"normal"|"blocked")){
            let raw:Option<String>=sqlx::query_scalar("SELECT decision_json FROM pan_archive_member_reviews WHERE file_id=? AND object_digest=? AND member_id=? AND policy_digest=?")
                .bind(&parent.file_id).bind(&prepared.digest).bind(&member.id).bind(&policy).fetch_optional(&app.pool).await?;
            raw.and_then(|raw|serde_json::from_str::<Decision>(&raw).ok()).filter(completed)
                .filter(|decision|decision.status=="blocked"||!single_images.contains(&member.id)||
                    decision.evidence.as_array().is_some_and(|items|items.iter().any(|item|
                        item["qrOriginalChecked"]==true||item["qrVisualChecked"]==true)))
        }else{None};
        let hit=cached_decision.is_some();
        let decision=if let Some(value)=cached_decision{value}else{
            let remaining=member_deadline.saturating_duration_since(tokio::time::Instant::now());
            let budget=Duration::from_secs(if layouts.contains_key(&member.id){90}else{180});
            if remaining<Duration::from_secs(15) || new_reviews>=ARCHIVE_SAMPLE_TARGET*2 {
                pending+=1;
                continue;
            }
            let row=member_row(parent,&member);
            new_reviews+=1;
            let inspection_task=async{
                if let Some(layout)=layouts.get(&member.id){
                    let bytes=fs::read(&member.path).await.map_err(|_|AppError::bad("压缩包图片组读取失败"))?;
                    let item=Inspection{detected:"jpeg".into(),text:format!("这是压缩包中的{}张资源图片，图格从左至右、从上至下编号。必须检查所有图格；存在具体风险时指出图格编号；看不清时inspectionSufficient=false。",layout.len()),images:vec![format!("data:image/jpeg;base64,{}",STANDARD.encode(bytes))],evidence:vec![json!({"imageContactSheet":true,"columns":6,"nativeResolutionPreserved":true,"members":layout})],..Default::default()};
                    provider_decision(&config,&row,item).await
                }else{Box::pin(inspect_local(app,&row,rules,&member.path)).await}
            };
            let value=match tokio::time::timeout(budget.min(remaining),inspection_task).await{
                Ok(Ok(value))=>value,
                Ok(Err(_))=>manual("压缩包成员内容检测暂不可用",json!({"member":short(&member.name,300)}),true),
                Err(_) if remaining<budget=>{pending+=1;continue},
                Err(_)=>manual("压缩包成员内容检测超时，已完成部分将继续保留",json!({"member":short(&member.name,300)}),true),
            };
            store(app,parent,&prepared.digest,&member.id,&policy,&value).await?;value
        };
        if decision.status=="blocked"{return Ok(blocked_member(decision,&member,inspection))}
        let complete=completed(&decision);
        if complete{
            inspected+=1;
            // A contact sheet checks each original at native resolution in one model call.
            sampled_files+=layouts.get(&member.id).map_or(1,Vec::len);
        }else{pending+=1}
        summaries.push(json!({"name":short(&member.name,100),"sha256":member.digest,"bytes":member.size,"status":decision.status,"reviewed":complete,"description":short(&decision.reason,200),"cacheHit":hit}));
    }
    inspection.evidence.push(json!({"archiveStaticSamples":samples,"archiveMemberReviews":summaries,"archiveMediaMembers":total_media,"archiveMediaInspected":inspected,"archiveSampledFiles":sampled_files,"archiveMediaInspectionComplete":pending==0}));
    for value in summaries.iter().filter(|v|v["reviewed"]==true){if text.chars().count()<MAX_TEXT_BYTES{text.push_str(&short(&format!("\n已实际审核的图片或音视频：{}\n内容：{}\n",value["name"],value["description"]),MAX_TEXT_BYTES.saturating_sub(text.chars().count())));}}
    inspection.text=short(&text,24000);
    inspection.evidence.push(json!({"archiveReviewVersion":POLICY_VERSION,"archiveContentsPrepared":pending==0}));
    if pending>0 {inspection.evidence.push(json!({"mandatoryInsufficient":true}));}
    let verdict=provider_decision(&config,parent,inspection).await?;
    let observed_static_content=inspected==0 && verdict.evidence.as_array().is_some_and(|items|items.iter().any(|item|
        item["archiveStaticSamples"].as_array().is_some_and(|entries|entries.iter().any(|entry|entry["bytes"].as_u64().unwrap_or(0)>0))))
        && model_observation_description(&verdict.evidence).is_some();
    if pending>0 && (verdict.retry || sampled_files<total_media.min(ARCHIVE_SAMPLE_TARGET) && !observed_static_content && verdict.status!="blocked"){
        return Ok(manual(&format!("压缩包内容检测中：已取得 {inspected}/{total_media} 项结果，保留进度并复检"),verdict.evidence,true))
    }
    Ok(verdict)
})}

pub(super) fn requires_repair(reason:&str)->bool{
    ["archive_invalid_directory","archive_compression_unsupported","archive_nested_format_unsupported","archive_format_unsupported","archive_entry_limit","archive_expansion_limit","archive_depth_limit","archive_unsafe_path","archive_checksum_failed","archive_size_mismatch","archive_media_limit","media_playlist_unresolved"].iter().any(|v|reason.contains(v))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn archive_paths_distinguish_outside_targets_from_internal_links(){
        assert!(escapes_root("../folder",0));assert!(escapes_root("a/../../outside",0));
        assert!(escaped_link("app/link","/absolute"));assert!(escaped_link("app/link","../../outside"));
        assert!(!escaped_link("app/bin/link","../Resources/bin"));assert!(!escapes_root("app/Contents",0));
    }
    fn tar_bytes(files:&[(&str,&[u8])])->Vec<u8>{
        let mut output=tar::Builder::new(Vec::new());for (name,bytes) in files{let mut h=tar::Header::new_gnu();h.set_size(bytes.len()as u64);h.set_mode(0o644);h.set_cksum();output.append_data(&mut h,*name,*bytes).unwrap();}output.into_inner().unwrap()
    }
    #[tokio::test] async fn tar_and_gzip_inspect_bodies_nested_archives_and_reject_links_or_truncation(){
        let root=std::env::temp_dir().join(format!("rustpan-tar-test-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let nested=zip_bytes(&[("renamed.bin",b"\0\0\0\x18ftypisomvideo")]);let bytes=tar_bytes(&[("readme.txt",b"actual text"),("inside.zip",&nested)]);
        let path=root.join("input.tar");std::fs::write(&path,&bytes).unwrap();let prepared=prepare(path.clone(),root.join("a")).unwrap();assert_eq!(prepared.members.len(),2);assert!(prepared.members.iter().any(|m|media_magic(&m.prefix)));assert_eq!(prepared.nested,1);
        let mut gzip=flate2::write::GzEncoder::new(Vec::new(),flate2::Compression::default());gzip.write_all(&bytes).unwrap();let compressed=gzip.finish().unwrap();let gz=root.join("input.gz");std::fs::write(&gz,compressed).unwrap();assert_eq!(prepare(gz,root.join("b")).unwrap().members.len(),2);
        std::fs::write(&path,&bytes[..600]).unwrap();assert!(prepare(path.clone(),root.join("c")).is_err());
        let mut builder=tar::Builder::new(Vec::new());let mut link=tar::Header::new_gnu();link.set_entry_type(tar::EntryType::Symlink);link.set_size(0);link.set_path("escape").unwrap();link.set_link_name("/etc/passwd").unwrap();link.set_cksum();builder.append(&link,std::io::empty()).unwrap();std::fs::write(&path,builder.into_inner().unwrap()).unwrap();assert!(prepare(path.clone(),root.join("d")).err().unwrap().contains("path_escape"));
        let mut bad=bytes.clone();bad[10]^=1;std::fs::write(&path,bad).unwrap();assert!(prepare(path.clone(),root.join("e")).err().unwrap().contains("checksum"));
        let mut metadata=tar::Header::new_gnu();metadata.set_entry_type(tar::EntryType::XHeader);metadata.set_size(100_000_000);metadata.set_cksum();let mut bomb=metadata.as_bytes().to_vec();bomb.extend_from_slice(&[0;1024]);std::fs::write(&path,bomb).unwrap();assert!(prepare(path.clone(),root.join("f")).err().unwrap().contains("entry_limit"));
        let mut trailing=bytes;trailing.extend_from_slice(b"hidden uninspected payload");std::fs::write(&path,trailing).unwrap();assert!(prepare(path,root.join("g")).is_err());
    }
    fn zip_bytes(files:&[(&str,&[u8])])->Vec<u8>{
        let mut zip=zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name,bytes) in files{zip.start_file(*name,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();zip.write_all(bytes).unwrap();}
        zip.finish().unwrap().into_inner()
    }
    #[tokio::test] async fn archive_extracts_every_member_and_nested_media_with_generated_paths(){
        let root=std::env::temp_dir().join(format!("rustpan-archive-test-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let nested=zip_bytes(&[("renamed.bin",b"\0\0\0\x18ftypisomvideo")]);let outer=zip_bytes(&[("readme.txt",b"a benign readme"),("nested.zip",&nested),("image.png",b"\x89PNG\r\n\x1a\nimage")]);
        let path=root.join("input.zip");std::fs::write(&path,outer).unwrap();let result=prepare(path,root.join("unpacked")).unwrap();
        assert_eq!(result.members.len(),3);assert_eq!(result.nested,1);assert!(result.members.iter().any(|m|media_magic(&m.prefix)));assert!(result.members.iter().all(|m|m.path.parent()==Some(result._temporary.0.as_path())));
    }
    #[tokio::test] async fn archive_rejects_traversal_corruption_and_excessive_depth(){
        let root=std::env::temp_dir().join(format!("rustpan-archive-test-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let path=root.join("bad.zip");std::fs::write(&path,zip_bytes(&[("../../escape.mp4",b"fixture")])).unwrap();assert!(prepare(path.clone(),root.join("a")).err().unwrap().contains("path_escape"));
        std::fs::write(&path,b"PK\x03\x04broken").unwrap();assert!(prepare(path.clone(),root.join("b")).err().unwrap().contains("invalid_directory"));
        let mut bytes=zip_bytes(&[("leaf.txt",b"leaf")]);for _ in 0..5{bytes=zip_bytes(&[("nested.zip",&bytes)]);}
        std::fs::write(&path,bytes).unwrap();assert!(prepare(path,root.join("c")).err().unwrap().contains("depth_limit"));
    }
    #[test] fn media_signatures_and_repair_states_do_not_depend_on_names(){
        assert!(media_magic(b"ID3audio"));assert!(media_magic(b"OggSaudio"));assert!(media_magic(b"RIFFxxxxWAVEaudio"));assert!(playlist(b"#EXTM3U\nhttps://untrusted.invalid/", "txt"));
        assert!(!requires_repair("压缩包内容检测中：已完成1/2个音视频"));assert!(requires_repair("archive_checksum_failed"));
        assert!(!safe_entry("/absolute/file",None));assert!(!safe_entry("a/link",Some(0o120777)));assert!(safe_entry("地图/level.dat",Some(0o100644)));
    }
    #[test]fn media_hints_distinguish_typescript_and_utf16_application_resources(){
        assert!(!media_magic(b"\xff\xfe\xff\x0eSketchUp Model"));assert!(!media_magic(b"\xff\xff\xff\xff"));assert!(media_magic(b"\xff\xfb\x90\x64"));assert!(media_magic(b"\xff\xf1\x50\x80"));
        let item=classify("index.d.ts","ts",b"import {EventEmitter} from 'events';\nexport interface Options {}");assert!(text_transport_suffix("ts",&item));
        assert!(!text_transport_suffix("ts",&classify("video.ts","ts",b"\x47\0\x12\0")));assert!(!text_transport_suffix("mp4",&item));
    }
    #[tokio::test] async fn archive_checks_compressed_application_data_without_mistaking_it_for_media(){
        let mut gzip=flate2::write::GzEncoder::new(Vec::new(),flate2::Compression::default());gzip.write_all(b"\x0a\0\0NBT fixture data").unwrap();let gzip=gzip.finish().unwrap();
        let root=std::env::temp_dir().join(format!("rustpan-archive-test-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let path=root.join("world.zip");std::fs::write(&path,zip_bytes(&[("data/level.dat",&gzip)])).unwrap();let result=prepare(path,root.join("unpacked")).unwrap();assert_eq!(result.members.len(),1);assert_eq!(result.nested,1);assert!(result.members[0].prefix.starts_with(b"\x0a"));
    }
    #[tokio::test] async fn opaque_application_resource_is_not_an_archive_based_on_its_suffix(){
        let root=std::env::temp_dir().join(format!("rustpan-opaque-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let path=root.join("application.zip");let body=b"\x83\x26\xbe\x3f\x93\x3b\xc7\x6fopaque application resource";
        std::fs::write(&path,zip_bytes(&[("assets/classes0.jar",body)])).unwrap();let prepared=prepare(path,root.join("decoded")).unwrap();
        assert_eq!(prepared.members.len(),1);assert_eq!(prepared.nested,0);assert_eq!(std::fs::read(&prepared.members[0].path).unwrap(),body);
    }
    #[tokio::test]async fn self_extracting_container_is_read_without_executing_its_stub(){
        let root=std::env::temp_dir().join(format!("rustpan-sfx-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let path=root.join("book.7z");let mut body=vec![0u8;128];body[..2].copy_from_slice(b"MZ");body.extend(zip_bytes(&[("book.txt",b"actual book content")]));std::fs::write(&path,body).unwrap();
        let prepared=prepare(path,root.join("decoded")).unwrap();assert_eq!(prepared.members.len(),1);assert_eq!(std::fs::read(&prepared.members[0].path).unwrap(),b"actual book content");
    }
    #[tokio::test]async fn java_rooted_resources_are_hash_extracted_only_with_a_real_manifest(){
        let root=std::env::temp_dir().join(format!("rustpan-jar-path-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let bytes=zip_bytes(&[("META-INF/MANIFEST.MF",b"Manifest-Version: 1.0\n"),("/resource.pom",b"actual dependency metadata")]);let source=root.join("source.zip");std::fs::write(&source,bytes).unwrap();let output=root.join("out");std::fs::create_dir(&output).unwrap();let mut members=Vec::new();
        unpack_zip(&source,&output,"library.jar","key",1,&mut Bounds::default(),&mut members).unwrap();assert_eq!(members.len(),2);assert!(members.iter().any(|m|std::fs::read(&m.path).unwrap()==b"actual dependency metadata"));assert!(!output.join("resource.pom").exists());
        assert!(unpack_zip(&source,&output,"ordinary.zip","key2",1,&mut Bounds::default(),&mut Vec::new()).unwrap_err().contains("path_escape"));
        std::fs::write(&source,zip_bytes(&[("META-INF/MANIFEST.MF",b"Manifest-Version: 1.0\n"),("/../escape.pom",b"x")])).unwrap();assert!(unpack_zip(&source,&output,"library.jar","key3",1,&mut Bounds::default(),&mut Vec::new()).unwrap_err().contains("path_escape"));
    }
    #[tokio::test]async fn larger_application_trees_still_have_a_global_entry_bound(){
        let root=std::env::temp_dir().join(format!("rustpan-tree-bound-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());let source=root.join("sample.zip");std::fs::write(&source,zip_bytes(&[("a.txt",b"a"),("b.txt",b"b")])).unwrap();let output=root.join("out");std::fs::create_dir(&output).unwrap();let mut bounds=Bounds{entries:MAX_ENTRIES-1,..Default::default()};assert!(unpack_zip(&source,&output,"","",0,&mut bounds,&mut Vec::new()).unwrap_err().contains("entry_limit"));
    }
    #[tokio::test] async fn archive_resource_images_keep_native_resolution_and_large_images_stay_individual(){
        let root=std::env::temp_dir().join(format!("rustpan-archive-images-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
        let mut members=Vec::new();
        for (index,size) in [64u32,96,300].into_iter().enumerate(){
            let path=root.join(format!("source-{index}.png"));let image=image::RgbaImage::from_pixel(size,size,image::Rgba([30,60,90,255]));image.save(&path).unwrap();let bytes=std::fs::read(&path).unwrap();
            members.push(Member{id:format!("source-{index}"),name:format!("icon-{index}.png"),path,size:bytes.len()as u64,digest:hex::encode(Sha256::digest(&bytes)),prefix:bytes[..bytes.len().min(PREFIX_BYTES)].to_vec(),link:false});
        }
        let (reviews,layouts,qr)=group_small_images(members,root.clone()).unwrap();assert!(qr.is_none());assert_eq!(reviews.len(),2);assert_eq!(layouts.len(),1);let cells=layouts.values().next().unwrap();assert_eq!(cells.len(),2);assert_eq!(cells[0]["width"],64);assert_eq!(cells[1]["height"],96);assert_eq!(cells[0]["nativeResolutionPreserved"],true);assert!(reviews.iter().any(|v|v.id=="source-2"));
    }
    #[tokio::test]async fn a_single_tiny_icon_gets_a_visible_native_plus_nearest_sheet(){
        let root=std::env::temp_dir().join(format!("rustpan-one-icon-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());let path=root.join("icon.png");image::RgbaImage::from_pixel(16,16,image::Rgba([10,40,70,255])).save(&path).unwrap();let bytes=std::fs::read(&path).unwrap();let member=Member{id:"icon".into(),name:"icon.png".into(),size:bytes.len()as u64,digest:hex::encode(Sha256::digest(&bytes)),prefix:bytes,path,link:false};let (images,layouts,qr)=group_small_images(vec![member],root.clone()).unwrap();assert!(qr.is_none());assert_eq!(images.len(),1);let layout=layouts.values().next().unwrap();assert_eq!(layout.len(),1);assert_eq!(layout[0]["nearestPixelScale"],8);assert_eq!(layout[0]["nativeResolutionPreserved"],true);
        let source=root.join("hidden.zip");std::fs::write(&source,zip_bytes(&[("not-an-empty-directory/",b"hidden body")])).unwrap();assert!(prepare(source,root.join("decoded")).err().unwrap().contains("size_mismatch"));
    }
    #[test] fn archive_cache_never_promotes_pending_or_uninspectable_policy_decisions(){
        let pending=manual("未能完成内容检测",json!({}),true);assert!(!completed(&pending));
        let policy=no_violation_found("仅有目录",json!({}),"");assert!(!completed(&policy));
        let safe=Decision{status:"normal".into(),source:"ai".into(),provider:"fixture".into(),risk:0.0,reason:"画面为公园里的骑行活动".into(),evidence:json!([]),retry:false};assert!(completed(&safe));
        let mut legacy_audio=safe.clone();legacy_audio.evidence=json!([{"audioTranscript":true}]);assert!(!completed(&legacy_audio));legacy_audio.evidence=json!([{"audioTranscript":true,"audioSoundObservedVersion":2}]);assert!(completed(&legacy_audio));
    }
    #[test]fn actual_icon_observation_is_not_lost_because_of_a_policy_verdict(){
        let mut picture=no_violation_found("三张灰色界面图标，包含方形按钮和细小彩色像素",json!([{"imageContactSheet":true,"members":[{"width":16,"height":16}]},{"modelDecision":{"evidenceKind":"image","inspectionSufficient":false}}]),"fixture");assert!(completed(&picture));
        picture.reason="暂未发现问题，允许访问".into();assert!(!completed(&picture));picture.reason="仅有文件名，未取得实际画面".into();assert!(!completed(&picture));
    }
    #[tokio::test]async fn zip_symlinks_are_inert_metadata_never_followed(){
        let root=std::env::temp_dir().join(format!("rustpan-link-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());let source=root.join("links.zip");
        let mut writer=zip::ZipWriter::new(std::fs::File::create(&source).unwrap());writer.add_symlink("bin/tool.mp4","../Resources/tool",zip::write::SimpleFileOptions::default()).unwrap();writer.finish().unwrap();let dest=root.join("decoded");std::fs::create_dir(&dest).unwrap();let mut members=Vec::new();unpack_zip(&source,&dest,"","",0,&mut Bounds::default(),&mut members).unwrap();assert_eq!(members.len(),1);assert!(members[0].link);assert_eq!(std::fs::read(&members[0].path).unwrap(),b"../Resources/tool");assert!(!dest.join("bin").exists());
    }
    /// Run only with an explicitly selected, local fixture and the private runtime
    /// environment. Calls the real inspector without starting workers or changing
    /// file/queue decisions; only resumable member evidence may be saved.
    #[test]fn apple_metadata_requires_a_valid_table_and_empty_resource_fork(){
        let mut b=vec![0u8;82];b[..8].copy_from_slice(b"\x00\x05\x16\x07\x00\x02\x00\x00");b[24..26].copy_from_slice(&2u16.to_be_bytes());
        for (at,id,start,length) in [(26,9u32,50u32,32u32),(38,2,82,0)]{b[at..at+4].copy_from_slice(&id.to_be_bytes());b[at+4..at+8].copy_from_slice(&start.to_be_bytes());b[at+8..at+12].copy_from_slice(&length.to_be_bytes());}
        assert!(apple_double_metadata(&b,82));b[46..50].copy_from_slice(&1u32.to_be_bytes());assert!(!apple_double_metadata(&b,82));assert!(!apple_double_metadata(b"not an image",12));
    }
    #[tokio::test]
    #[ignore = "requires explicitly selected local fixture and private database environment"]
    async fn selected_real_archive_fixture(){
        let id=std::env::var("ARCHIVE_TEST_FILE_ID").expect("explicit fixture required");
        assert!(id.len()==32&&id.bytes().all(|v|v.is_ascii_hexdigit()));
        let pool=sqlx::mysql::MySqlPoolOptions::new().max_connections(2).after_connect(|c,_|Box::pin(async move{sqlx::query("SET time_zone='+00:00'").execute(c).await?;Ok(())})).connect(&std::env::var("DATABASE_URL").expect("private database environment required")).await.expect("fixture database unavailable");
        let key:[u8;32]=hex::decode(std::env::var("APP_KEY").expect("private runtime key required")).unwrap().try_into().unwrap();
        let app=App{pool,key,url:"http://127.0.0.1".into(),captcha:true,token_minutes:1,schema:Arc::new(json!({})),gates:Arc::new(std::sync::Mutex::new(auth::Gates::default())),passwords:Arc::new(tokio::sync::Semaphore::new(1)),imports:Arc::new(tokio::sync::Semaphore::new(1)),started:std::time::Instant::now()};
        let row=file(&app,&id).await.unwrap();
        let materialized=if std::env::var_os("ARCHIVE_TEST_PATH").is_none(){Some(crate::pan_storage::materialize(&app,&row,MAX_MATERIALIZE_BYTES).await.unwrap())}else{None};
        let path=if let Ok(value)=std::env::var("ARCHIVE_TEST_PATH"){PathBuf::from(value)}else{materialized.as_ref().unwrap().path.clone()};
        let rules=sqlx::query_as::<_,Rule>("SELECT * FROM pan_moderation_rules WHERE enabled=1 ORDER BY rule_id LIMIT 500").fetch_all(&app.pool).await.unwrap();
        let decision=inspect_local(&app,&row,&rules,&path).await.unwrap();
        let archive_evidence=decision.evidence.as_array().into_iter().flatten().filter(|v|v.get("archive").is_some()||v.get("archiveMemberReviews").is_some()||v.get("archiveError").is_some()).cloned().collect::<Vec<_>>();
        let output=json!({"fileId":id,"status":decision.status,"source":decision.source,"risk":decision.risk,"description":decision.reason,"retry":decision.retry,"archiveEvidence":archive_evidence});
        let path=std::env::var("ARCHIVE_TEST_OUTPUT").expect("explicit output path required");std::fs::write(path,serde_json::to_vec_pretty(&output).unwrap()).unwrap();
        drop(materialized);tokio::time::sleep(Duration::from_millis(500)).await;
        if let Ok(expected)=std::env::var("ARCHIVE_TEST_EXPECTED"){assert_eq!(decision.status,expected);}
    }
}
