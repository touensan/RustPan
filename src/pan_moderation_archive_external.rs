//! Read external decoders through bounded stdout; never extract archive paths.
use super::*;
use std::os::fd::AsRawFd;
use std::process::{Command,Stdio};
use std::os::unix::process::CommandExt;
struct Process(std::process::Child);
impl Drop for Process{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
fn nonblocking(fd:i32)->std::result::Result<(),String>{
    let flags=unsafe{libc::fcntl(fd,libc::F_GETFL)};
    if flags<0||unsafe{libc::fcntl(fd,libc::F_SETFL,flags|libc::O_NONBLOCK)}<0{return Err("archive_decoder_io_failed".into())}Ok(())
}
fn run(path:&FsPath,member:Option<&str>,output:Option<&FsPath>,limit:u64)->std::result::Result<Vec<u8>,String>{
    let bundled=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.join("tools/7zz"))).filter(|p|p.is_file());
    let binary=crate::env("RUSTPAN_7ZIP_BIN",bundled.as_deref().and_then(FsPath::to_str).unwrap_or("/usr/bin/7z"));if !FsPath::new(&binary).is_absolute(){return Err("archive_decoder_unavailable".into())}
    let mut command=Command::new("nice");command.args(["-n","15",&binary]);
    if member.is_some(){command.args(["x","-so","-bd","-bb0","-bsp0"]);}else{command.args(["l","-slt","-ba"]);}
    command.args(["-spd","-mmt=2","-sccUTF-8","-p__rustpan_no_password__","--"]).arg(path);
    if let Some(name)=member.filter(|name|!name.is_empty()){command.arg(name);}
    unsafe{command.pre_exec(||{let limit=libc::rlimit{rlim_cur:512*1024*1024,rlim_max:512*1024*1024};if libc::setrlimit(libc::RLIMIT_AS,&limit)!=0{return Err(std::io::Error::last_os_error())}Ok(())});}
    let mut child=Process(command.env("LC_ALL","C.UTF-8").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_|"archive_decoder_unavailable")?);
    let mut stdout=child.0.stdout.take().ok_or("archive_decoder_io_failed")?;let mut stderr=child.0.stderr.take().ok_or("archive_decoder_io_failed")?;
    nonblocking(stdout.as_raw_fd())?;nonblocking(stderr.as_raw_fd())?;
    let mut destination=match output{Some(p)=>Some(std::fs::OpenOptions::new().create_new(true).write(true).open(p).map_err(|_|"archive_workspace_unavailable")?),None=>None};
    let mut text=Vec::new();let mut errors=Vec::new();let mut count=0u64;let mut out_done=false;let mut err_done=false;let mut status=None;let start=std::time::Instant::now();let mut buffer=[0u8;65536];
    loop{
        if start.elapsed()>Duration::from_secs(90){return Err("archive_decoder_timeout".into())}
        if !out_done{match stdout.read(&mut buffer){
            Ok(0)=>out_done=true,Ok(n)=>{count+=n as u64;if count>limit{return Err("archive_expansion_limit".into())}if let Some(f)=destination.as_mut(){f.write_all(&buffer[..n]).map_err(|_|"archive_workspace_unavailable")?;}else{text.extend_from_slice(&buffer[..n]);}},
            Err(e)if e.kind()==std::io::ErrorKind::WouldBlock=>{},Err(_)=>return Err("archive_decoder_io_failed".into()),
        }}
        if !err_done{match stderr.read(&mut buffer){Ok(0)=>err_done=true,Ok(n)=>{if errors.len()+n>65536{return Err("archive_decoder_output_limit".into())}errors.extend_from_slice(&buffer[..n]);},Err(e)if e.kind()==std::io::ErrorKind::WouldBlock=>{},Err(_)=>return Err("archive_decoder_io_failed".into())}}
        if status.is_none(){status=child.0.try_wait().map_err(|_|"archive_decoder_io_failed")?;}
        if out_done&&err_done&&status.is_some(){break}
        std::thread::sleep(Duration::from_millis(1));
    }
    if !status.is_some_and(|s|s.success()){
        let e=String::from_utf8_lossy(&errors).to_ascii_lowercase();
        return Err(if e.contains("password")||e.contains("encrypted"){"archive_encrypted_content_unreadable"}else{"archive_decoder_integrity_failed"}.into())
    }
    Ok(text)
}
fn records(text:&str)->std::result::Result<Vec<HashMap<String,String>>,String>{
    let mut rows=Vec::new();let mut row=HashMap::new();
    for line in text.lines().chain(std::iter::once("")){
        if line.is_empty(){if !row.is_empty(){rows.push(std::mem::take(&mut row));if rows.len()>MAX_ENTRIES{return Err("archive_entry_limit".into())}}continue}
        let (key,value)=line.split_once(" = ").ok_or("archive_decoder_directory_invalid")?;
        if row.insert(key.to_owned(),value.to_owned()).is_some(){return Err("archive_decoder_directory_invalid".into())}
    }
    Ok(rows)
}
pub(super) fn plain_pe(path:&FsPath)->bool{
    let Ok(raw)=run(path,None,None,8*1024*1024)else{return false};let Ok(text)=std::str::from_utf8(&raw)else{return false};let Ok(rows)=records(text)else{return false};
    !rows.is_empty()&&rows.iter().all(|r|r.contains_key("Characteristics")&&r.contains_key("Virtual Address"))
}
fn has_link(row:&HashMap<String,String>)->bool{row.iter().any(|(k,v)|(k.contains("Link")||k.contains("Reparse"))&&!v.trim().is_empty()&&!matches!(v.as_str(),"-"|"0"))}
const fn crc_table()->[u32;256]{let mut table=[0;256];let mut i=0;while i<256{let mut x=i as u32;let mut bit=0;while bit<8{x=if x&1!=0{(x>>1)^0xedb88320}else{x>>1};bit+=1;}table[i]=x;i+=1;}table}
const CRC_TABLE:[u32;256]=crc_table();
fn split_checked(reader:&mut std::fs::File,path:&FsPath,size:u64,expected:u32)->std::result::Result<(),String>{
    let mut output=std::fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(|_|"archive_workspace_unavailable")?;let mut left=size;let mut crc=!0u32;let mut buffer=[0u8;65536];
    while left>0{let cap=(left as usize).min(buffer.len());let n=reader.read(&mut buffer[..cap]).map_err(|_|"archive_read_failed")?;if n==0{return Err("archive_size_mismatch".into())}for &b in &buffer[..n]{crc=CRC_TABLE[((crc^b as u32)&255)as usize]^(crc>>8);}output.write_all(&buffer[..n]).map_err(|_|"archive_workspace_unavailable")?;left-=n as u64;}
    if !crc!=expected{return Err("archive_checksum_failed".into())}Ok(())
}
pub(super) fn unpack(path:&FsPath,root:&FsPath,chain:&str,chain_key:&str,depth:usize,bounds:&mut Bounds,members:&mut Vec<Member>)->std::result::Result<(),String>{
    if depth>MAX_DEPTH{return Err("archive_depth_limit".into())}
    let raw=run(path,None,None,8*1024*1024)?;let listing=std::str::from_utf8(&raw).map_err(|_|"archive_decoder_directory_invalid")?;let rows=records(listing)?;
    if rows.len()>MAX_ENTRIES.saturating_sub(bounds.entries){return Err("archive_entry_limit".into())}
    let packed=std::fs::metadata(path).map_err(|_|"archive_read_failed")?.len().max(1);let mut expected=0u64;let mut names=std::collections::HashSet::new();let started=std::time::Instant::now();
    // Validate every entry before starting any body. No archive path is written.
    for row in &rows{
        let name=row.get("Path").ok_or("archive_decoder_directory_invalid")?;
        if escapes_root(name,0) || row.get("Symbolic Link").is_some_and(|target|escaped_link(name,target)) ||
            row.get("Hard Link").is_some_and(|target|escapes_root(target,0)){return Err("archive_path_escape".into())}
        if !safe_entry(name,None)||name.chars().any(char::is_control)||!names.insert(name){return Err("archive_unsafe_path".into())}
        if row.get("Encrypted").is_some_and(|v|v=="+"){return Err("archive_encrypted_content_unreadable".into())}
        if has_link(row)||row.get("Anti").is_some_and(|v|v=="+"){return Err("archive_unsafe_path".into())}
        let attrs=row.get("Attributes").map(String::as_str).unwrap_or("");
        if attrs.split_whitespace().any(|s|s.starts_with(['l','b','c','p','s'])){return Err("archive_unsafe_path".into())}
        let size=row.get("Size").ok_or("archive_decoder_directory_invalid")?.parse::<u64>().map_err(|_|"archive_decoder_directory_invalid")?;
        expected=expected.checked_add(size).ok_or("archive_expansion_limit")?;
        if expected>MAX_EXPANDED.saturating_sub(bounds.total)||expected/packed>1000{return Err("archive_expansion_limit".into())}
    }
    bounds.entries+=rows.len();
    // Solid 7z members share a compressed block: extracting each member
    // separately repeatedly decodes the same large block. Decode once to a
    // bounded generated spool, then verify every member's exact length and CRC
    // before associating it with a listed name. No archive paths are extracted.
    let files=rows.iter().filter(|r|r.get("Folder").is_none_or(|v|v!="+")&&!r.get("Attributes").is_some_and(|v|v.starts_with('D'))).collect::<Vec<_>>();
    let batch=files.len()>1&&files.iter().any(|r|r.contains_key("Block"))&&files.iter().all(|r|r.get("CRC").is_some_and(|v|v.len()==8&&u32::from_str_radix(v,16).is_ok()));
    let spool=root.join(format!("stream-{}",hex::encode(Sha256::digest(chain_key))));
    let mut stream=if batch{run(path,Some(""),Some(&spool),expected)?;if std::fs::metadata(&spool).map_err(|_|"archive_read_failed")?.len()!=expected{return Err("archive_size_mismatch".into())}Some(std::fs::File::open(&spool).map_err(|_|"archive_read_failed")?)}else{None};
    for (index,row) in rows.into_iter().enumerate(){
        if started.elapsed()>Duration::from_secs(240){return Err("archive_decoder_timeout".into())}
        let name=&row["Path"];let size=row["Size"].parse::<u64>().map_err(|_|"archive_decoder_directory_invalid")?;
        if row.get("Folder").is_some_and(|v|v=="+")||row.get("Attributes").is_some_and(|v|v.starts_with('D')){if size!=0{return Err("archive_size_mismatch".into())}continue}
        bounds.total+=size;let id=hex::encode(Sha256::digest(format!("{chain_key}\0external\0{index}\0{name}")));let output=root.join(&id);
        if let Some(reader)=stream.as_mut(){let crc=u32::from_str_radix(&row["CRC"],16).map_err(|_|"archive_checksum_failed")?;split_checked(reader,&output,size,crc)?;}else{run(path,Some(name),Some(&output),size)?;}
        if std::fs::metadata(&output).map_err(|_|"archive_read_failed")?.len()!=size{return Err("archive_size_mismatch".into())}
        let digest=sha_file(&output)?;let mut prefix=Vec::new();std::fs::File::open(&output).map_err(|_|"archive_read_failed")?.take(PREFIX_BYTES as u64).read_to_end(&mut prefix).map_err(|_|"archive_read_failed")?;
        let full_name=if chain.is_empty(){name.clone()}else{format!("{chain}/{name}")};append_member(Member{id,name:full_name,path:output,size,digest,prefix,link:false},root,depth,bounds,members)?;
    }
    drop(stream);if batch{std::fs::remove_file(spool).map_err(|_|"archive_workspace_unavailable")?;}
    Ok(())
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn listing_rejects_ambiguous_fields(){assert!(records("Path = a\nSize = 1\n\nPath = b\nSize = 0\n").is_ok());assert!(records("Path = a\nPath = ../../b\n").is_err());assert!(records("Path = a\nmalformed\n").is_err());}
 #[test]fn empty_rar_link_metadata_does_not_turn_regular_files_into_links(){let mut rows=records("Path = actual.txt\nSize = 245\nSymbolic Link = \nHard Link = \nCopy Link = \n").unwrap();assert!(!has_link(&rows[0]));rows[0].insert("Symbolic Link".into(),"../target".into());assert!(has_link(&rows[0]));}
 #[tokio::test]async fn solid_archive_spool_preserves_names_sizes_and_per_member_crc(){
    let root=std::env::temp_dir().join(format!("rustpan-solid-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());std::fs::write(root.join("a.txt"),b"first actual body").unwrap();std::fs::write(root.join("b.txt"),b"second different body").unwrap();
    let decoder=crate::env("RUSTPAN_7ZIP_BIN","/usr/bin/7z");assert!(Command::new(decoder).current_dir(&root).args(["a","-t7z","-ms=on","solid.7z","a.txt","b.txt"]).stdout(Stdio::null()).status().unwrap().success());
    let out=root.join("out");std::fs::create_dir(&out).unwrap();let mut members=Vec::new();unpack(&root.join("solid.7z"),&out,"","",0,&mut Bounds::default(),&mut members).unwrap();assert_eq!(members.len(),2);
    for m in members{assert_eq!(std::fs::read(m.path).unwrap(),if m.name=="a.txt"{b"first actual body".as_slice()}else{b"second different body".as_slice()});}
    std::fs::write(root.join("crc"),b"123456789").unwrap();let mut input=std::fs::File::open(root.join("crc")).unwrap();split_checked(&mut input,&root.join("ok"),9,0xcbf43926).unwrap();let mut input=std::fs::File::open(root.join("crc")).unwrap();assert!(split_checked(&mut input,&root.join("wrong"),9,0).unwrap_err().contains("checksum_failed"));
 }
 #[tokio::test]async fn stdout_extraction_checks_bodies_paths_and_output_limits(){
    let root=std::env::temp_dir().join(format!("rustpan-external-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());
    let source=root.join("sample.zip");let mut z=zip::ZipWriter::new(std::fs::File::create(&source).unwrap());z.start_file("folder/a.txt",zip::write::SimpleFileOptions::default()).unwrap();z.write_all(b"actual body").unwrap();z.finish().unwrap();
    let output=root.join("decoded");std::fs::create_dir(&output).unwrap();let mut b=Bounds::default();let mut m=Vec::new();unpack(&source,&output,"","",0,&mut b,&mut m).unwrap();assert_eq!(m.len(),1);assert_eq!(std::fs::read(&m[0].path).unwrap(),b"actual body");assert!(!output.join("folder").exists());
    assert!(run(&source,Some("folder/a.txt"),Some(&root.join("too-small")),1).is_err());
    let unsafe_zip=root.join("unsafe.zip");let mut z=zip::ZipWriter::new(std::fs::File::create(&unsafe_zip).unwrap());z.start_file("../escaped.txt",zip::write::SimpleFileOptions::default()).unwrap();z.write_all(b"x").unwrap();z.finish().unwrap();assert!(unpack(&unsafe_zip,&output,"","",0,&mut Bounds::default(),&mut Vec::new()).is_err());assert!(!root.join("escaped.txt").exists());
 }
 #[tokio::test]async fn encrypted_headers_are_not_misreported_as_decoder_failures(){
    let root=std::env::temp_dir().join(format!("rustpan-encrypted-{}",auth::random_hex(8)));std::fs::create_dir(&root).unwrap();let _guard=TempDirectory(root.clone());std::fs::write(root.join("content.txt"),b"fixture body").unwrap();
    let decoder=crate::env("RUSTPAN_7ZIP_BIN","/usr/bin/7z");let status=Command::new(decoder).current_dir(&root).args(["a","-t7z","-pfixture-only","-mhe=on","sealed.7z","content.txt"]).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();assert!(status.success());
    assert_eq!(run(&root.join("sealed.7z"),None,None,65536).unwrap_err(),"archive_encrypted_content_unreadable");
 }
}
