//! Limited local review, also usable on hosts without FFmpeg or an AI account.
use super::*;

pub(super) fn qr_enabled()->bool {crate::env("RUSTPAN_BLOCK_QR","false")=="true"}

pub(super) fn outcome(mut inspection:Inspection)->Decision {
    for item in &mut inspection.evidence {
        if let Some(profile)=item.get_mut("previewProfile") {
            if profile["status"]=="detected" && profile["kind"]!="unsupported" {
                profile["status"]=json!("ready");
            }
        }
    }
    let speech=inspection.evidence.iter().any(|e|e["audioTranscript"]==true);
    let summary=if speech {"已对语音转写抽样检查，仅覆盖可辨语音。"}
        else if inspection.detected=="audio" {"未取得可辨语音，仅完成基础检查。"}
        else {"已执行本站启用的本地规则。"};
    inspection.evidence.push(json!({"decisionBasis":"local_rules","externalAI":false,"inspectionComplete":false}));
    Decision{status:"normal".into(),source:"policy".into(),provider:INSPECTION_LIMITED.into(),risk:0.0,
        reason:format!("{summary} 未启用外部 AI 审核，检测范围有限。"),evidence:json!(inspection.evidence),retry:false}
}

// whisper.cpp's built-in decoder works directly on short recordings. Bound
// input size, decode memory, time and text. Never infer silence from empty ASR.
pub(super) async fn short_recording(path:&FsPath)->std::result::Result<(String,Value),String>{
    let bytes=fs::metadata(path).await.map_err(|_|"audio_metadata")?.len();
    if bytes==0 || bytes>8*1024*1024 {return Err("audio_requires_ffmpeg".into());}
    let (binary,model,timeout)=local_asr_config().ok_or("local_asr_unconfigured")?;
    let _permit=LOCAL_ASR_EXECUTIONS.get_or_init(||Arc::new(tokio::sync::Semaphore::new(1))).clone().acquire_owned().await.map_err(|_|"local_asr_unavailable")?;
    let input=path.to_str().ok_or("invalid_audio_path")?;
    let args=["--as=1073741824","--","nice","-n","15",&binary,"-m",&model,"-f",input,"-d","30000","-t","1","-p","1","-l","auto","-ng","-np","-nt"];
    let (code,output)=bounded_command("prlimit",&args,Duration::from_secs(timeout),MAX_AUDIO_SEGMENT_TEXT).await?;
    let text=String::from_utf8_lossy(&output).trim().to_owned();
    if code!=0 || !sound::real_speech(&text){return Err("no_verified_speech".into())}
    Ok((text,json!({"audioTranscript":true,"method":"whisper_local_sample","sampleLimitSeconds":30,"speechOnly":true})))
}
