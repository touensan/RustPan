//! Bounded visual derivatives for texture and animated WebP resources.
use super::*;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, RgbaImage, codecs::webp::WebPDecoder};
use std::io::Cursor;

const MAX_RESOURCE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PIXELS: u32 = 16_000_000;
const MAX_ANIMATION_WORK: u64 = 40_000_000;
const MAX_FRAMES: usize = 256;
const SAMPLE_FRAMES: usize = 8;

pub(super) fn pvr_header(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PVR\x03")
}

pub(super) fn pvr_rgba8(bytes:&[u8])->bool {
    pvr_header(bytes) && matches!(bytes.get(8..16),Some(b"rgba\x08\x08\x08\x08"|b"bgra\x08\x08\x08\x08"))
}

pub(super) fn animated_webp(bytes: &[u8]) -> bool {
    bytes.starts_with(b"RIFF") && bytes.get(8..16) == Some(b"WEBPVP8X")
        && bytes.get(20).is_some_and(|flags| flags & 2 != 0)
}

pub(super) fn pvr_image(bytes: &[u8]) -> Option<RgbaImage> {
    if !pvr_header(bytes) { return None; }
    let field = |offset: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?))
    };
    let format=field(8)?;
    let raw=pvr_rgba8(bytes);
    let block_bytes=if raw {0}else{
        if field(12)?!=0 { return None; }
        match format {6|22|24=>8, 23=>16, _=>return None}
    };
    let (width,height)=(field(28)?,field(24)?);
    let pixels=width.checked_mul(height)?;
    if (raw && field(20)?!=0) || field(32)?!=1 || field(36)?!=1 || field(40)?!=1
        || pixels==0 || pixels>MAX_PIXELS || width.max(height)>8192 { return None; }
    let levels=field(44)?;
    if !(1..=width.max(height).ilog2()+1).contains(&levels) { return None; }
    let offset=52usize.checked_add(field(48)? as usize)?;
    let level_size=|level: u32| {
        let w=(width >> level).max(1) as usize;
        let h=(height >> level).max(1) as usize;
        if raw {w*h*4}else{w.div_ceil(4)*h.div_ceil(4)*block_bytes}
    };
    let expected=(0..levels).map(level_size).sum::<usize>();
    let payload=bytes.get(offset..)?;
    if payload.len()!=expected { return None; }
    if raw {
        let mut rgba=payload[..level_size(0)].to_vec();
        if bytes[8]==b'b' {
            for pixel in rgba.chunks_exact_mut(4) { pixel.swap(0,2); }
        }
        return RgbaImage::from_raw(width,height,rgba);
    }
    let mut decoded=vec![0u32;pixels as usize];
    let decode=match format {
        6=>texture2ddecoder::decode_etc1,
        22=>texture2ddecoder::decode_etc2_rgb,
        23=>texture2ddecoder::decode_etc2_rgba8,
        24=>texture2ddecoder::decode_etc2_rgba1,
        _=>return None,
    };
    decode(&payload[..level_size(0)],width as usize,height as usize,&mut decoded).ok()?;
    let rgba=decoded.into_iter().flat_map(|color| {let [b,g,r,a]=color.to_le_bytes(); [r,g,b,a]}).collect();
    RgbaImage::from_raw(width,height,rgba)
}

fn webp_frame_count(bytes: &[u8]) -> Option<usize> {
    if !animated_webp(bytes) { return None; }
    let length=u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
    if length.checked_add(8)?!=bytes.len() { return None; }
    let mut remaining=bytes.get(12..)?;
    let mut count=0;
    while !remaining.is_empty() {
        let header=remaining.get(..8)?;
        let size=u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
        remaining=remaining.get(8usize.checked_add(size)?.checked_add(size%2)?..)?;
        if &header[..4]==b"ANMF" {
            count+=1;
            if count>MAX_FRAMES { return None; }
        }
    }
    (count>0).then_some(count)
}

fn encode_frame(frame: RgbaImage) -> std::result::Result<String,String> {
    let rgb=DynamicImage::ImageRgba8(frame).thumbnail(960,960).into_rgb8();
    let mut encoded=Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded,78).encode_image(&rgb)
        .map_err(|_|"resource_image_derivative_failed".to_owned())?;
    if encoded.is_empty()||encoded.len()>MAX_AI_IMAGE_BYTES as usize { return Err("resource_image_derivative_limit".into()); }
    Ok(format!("data:image/jpeg;base64,{}",STANDARD.encode(encoded)))
}

fn animated_frames(bytes: &[u8]) -> std::result::Result<(Vec<String>,Value),String> {
    let count=webp_frame_count(bytes).ok_or("webp_animation_invalid_or_too_large")?;
    let mut decoder=WebPDecoder::new(Cursor::new(bytes)).map_err(|_|"webp_animation_header_invalid")?;
    let (width,height)=decoder.dimensions();
    let pixels=u64::from(width)*u64::from(height);
    if !decoder.has_animation() || pixels==0 || pixels>u64::from(MAX_PIXELS)
        || pixels.saturating_mul(count as u64)>MAX_ANIMATION_WORK { return Err("webp_animation_decode_limit".into()); }
    let mut limits=image::Limits::default();limits.max_alloc=Some(128*1024*1024);
    decoder.set_limits(limits).map_err(|_|"webp_animation_decode_limit")?;
    let desired=count.min(SAMPLE_FRAMES);
    let indices=(0..desired).map(|n| n*(count-1)/(desired-1).max(1)).collect::<Vec<_>>();
    let mut images=Vec::new();
    let mut decoded=0;
    for (index,result) in decoder.into_frames().enumerate() {
        if index>=count { return Err("webp_animation_frame_count_mismatch".into()); }
        let frame=result.map_err(|_|"webp_animation_frame_invalid")?;
        if indices.contains(&index) { images.push(encode_frame(frame.into_buffer())?); }
        decoded+=1;
    }
    if decoded!=count || images.len()!=desired { return Err("webp_animation_frame_count_mismatch".into()); }
    Ok((images,json!({"tool":"image WebP","imageAnimation":true,"framesDecoded":count,
        "framesSampled":indices,"sourceDimensions":[width,height],"derivedFormat":"jpeg"})))
}

pub(super) async fn material(path:&FsPath,format:&str) -> std::result::Result<(Vec<String>,Value),String> {
    let file=fs::File::open(path).await.map_err(|_|"resource_image_read_failed")?;
    let mut bytes=Vec::new();
    file.take(MAX_RESOURCE_BYTES+1).read_to_end(&mut bytes).await.map_err(|_|"resource_image_read_failed")?;
    if bytes.len() as u64>MAX_RESOURCE_BYTES { return Err("resource_image_bytes_limit".into()); }
    let pvr=format=="pvr";
    tokio::task::spawn_blocking(move || {
        if !pvr { return animated_frames(&bytes); }
        let frame=pvr_image(&bytes).ok_or("pvr_invalid_or_unsupported")?;
        let dims=[frame.width(),frame.height()];
        let (tool,kind)=if pvr_rgba8(&bytes){("PVR mip layout","pvr_v3_rgba8")}else{("texture2ddecoder","pvr_v3_etc")};
        Ok((vec![encode_frame(frame)?],json!({"tool":tool,"resourceImageFormat":kind,
            "sourceDimensions":dims,"derivedFormat":"jpeg"})))
    }).await.map_err(|_|"resource_image_worker_failed")?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp_chunk(tag:&[u8;4],payload:&[u8],target:&mut Vec<u8>) {
        target.extend_from_slice(tag);
        target.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        target.extend_from_slice(payload);
        if payload.len()%2!=0 { target.push(0); }
    }

    #[test]
    fn animated_webp_decodes_both_original_frames() {
        let mut body=b"WEBP".to_vec();
        webp_chunk(b"VP8X",&[2,0,0,0,1,0,0,1,0,0],&mut body);
        webp_chunk(b"ANIM",&[0,0,0,0,0,0],&mut body);
        for color in [[255,0,0],[0,0,255]] {
            let frame=image::RgbImage::from_pixel(2,2,image::Rgb(color));
            let mut still=Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut still)
                .encode(frame.as_raw(),2,2,image::ExtendedColorType::Rgb8).unwrap();
            let mut animation_frame=vec![0,0,0,0,0,0,1,0,0,1,0,0,50,0,0,2];
            animation_frame.extend_from_slice(&still[12..]);
            webp_chunk(b"ANMF",&animation_frame,&mut body);
        }
        let mut file=b"RIFF".to_vec();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend(body);
        let (images,evidence)=animated_frames(&file).unwrap();
        assert_eq!(evidence["framesSampled"],json!([0,1]));
        assert_eq!(images.len(),2);
        assert_ne!(images[0],images[1]);
        assert!(animated_frames(&file[..file.len()-1]).is_err());
    }

    #[test]
    fn rgba8_pvr_keeps_pixels_and_validates_mipmap_bytes() {
        let mut file=b"PVR\x03".to_vec();
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(b"rgba\x08\x08\x08\x08");
        for field in [0u32,0,2,2,1,1,1,2,0] { file.extend_from_slice(&field.to_le_bytes()); }
        file.extend_from_slice(&[10,20,90,128].repeat(4));
        file.extend_from_slice(&[0;4]);
        assert_eq!(pvr_image(&file).unwrap().get_pixel(1,1).0,[10,20,90,128]);
        file[8..12].copy_from_slice(b"bgra");
        assert_eq!(pvr_image(&file).unwrap().get_pixel(0,0).0,[90,20,10,128]);
        assert!(pvr_image(&file[..file.len()-4]).is_none());
    }

    #[test]
    fn recognizes_pvr_by_magic_and_only_decodes_complete_bounded_payloads() {
        let mut file=b"PVR\x03".to_vec();
        for x in [0u32,23,0,0,0,4,4,1,1,1,1,0] { file.extend_from_slice(&x.to_le_bytes()); }
        file.extend_from_slice(&[0u8;16]);
        assert_eq!(classify("aliased.png","png",&file).detected,"pvr");
        assert_eq!(pvr_image(&file).unwrap().dimensions(),(4,4));
        assert!(pvr_image(&file[..67]).is_none());
        file[28..32].copy_from_slice(&8193u32.to_le_bytes());
        assert!(pvr_image(&file).is_none());
    }
}
