//! On-demand, frame-level sound observations when the primary ten-second classifier is uncertain.
use super::*;

const MODEL: &str = "b8cc7ebd9edf3c16fcd79230e4c105316e8872c51ce447348176f75d6d35d570";

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct Report { model_sha256: String, source_sha256: String, windows: Vec<Window> }
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct Window { start_seconds: f64, duration_seconds: f64, events: Vec<Event> }
#[derive(Deserialize)]
struct Event { label: String, mean: f64, peak: f64, sustained: f64, at: f64 }

impl Report {
    fn checked(mut self, sha: &str, primary: &Value) -> Option<Self> {
        let primary = primary["windows"].as_array()?;
        if self.model_sha256 != MODEL || self.source_sha256 != sha || self.windows.len() != primary.len() { return None }
        for (w, p) in self.windows.iter_mut().zip(primary) {
            if (w.start_seconds - p["startSeconds"].as_f64()?).abs() > 0.002
                || (w.duration_seconds - p["durationSeconds"].as_f64()?).abs() > 0.002
                || w.events.is_empty() || w.events.len() > 32 { return None }
            for e in &w.events {
                if e.label.is_empty() || e.label.len() > 150 || e.label.chars().any(char::is_control)
                    || !(0.0..=1.0).contains(&e.peak) || !(0.0..=e.peak).contains(&e.mean)
                    || !(0.0..=e.peak).contains(&e.sustained) || !(0.0..w.duration_seconds).contains(&e.at) { return None }
            }
            w.events.sort_by(|a,b| b.sustained.total_cmp(&a.sustained));
        }
        Some(self)
    }
}

fn informative(label: &str) -> bool {
    !matches!(label, "Silence" | "Animal" | "Wild animals" | "Domestic animals, pets" | "Inside, small room"
        | "Inside, large room or hall" | "Outside, urban or manmade" | "Outside, rural or natural"
        | "Environmental noise" | "Noise" | "Sound effect" | "Recording" | "Field recording")
}

fn requires_words(e: &Event) -> bool {
    (speech(&e.label) || matches!(e.label.as_str(),"Babbling"|"Speech synthesizer"|"Chatter"))
        && (e.mean >= 0.12 || e.peak >= 0.30)
}

fn combine(primary: &Value, report: Report, sha: &str) -> Option<Observation> {
    let report = report.checked(sha,primary)?;
    let mut text = String::new();
    let mut has_speech = false;
    for (w, p) in report.windows.iter().zip(primary["windows"].as_array()?) {
        // Validate each primary window with the same observation rules as a standalone sample.
        let mut window = p.clone();
        window["startSeconds"] = json!(0.0);
        let one = json!({"version":primary["version"],"modelRevision":primary["modelRevision"],"modelSha256":primary["modelSha256"],
            "sourceSha256":primary["sourceSha256"],"sampleRate":primary["sampleRate"],"durationSeconds":w.duration_seconds,"windows":[window]});
        let primary_result = observation(&one,sha,w.duration_seconds);
        let ast_events = p["events"].as_array()?;
        let voices = ast_events.iter().filter(|e|speech(e["label"].as_str().unwrap_or(""))).filter_map(|e|e["score"].as_f64()).sum::<f64>();
        has_speech |= voices >= 0.12 || w.events.iter().any(requires_words);
        let start = w.start_seconds;
        let end = start + w.duration_seconds;
        match primary_result {
            Ok(o) => {
                // Strip the single-window relative offsets; the enclosing range identifies its position.
                let (_,labels) = o.text.split_once("] ")?;
                text.push_str(&format!("[实际声音事件 {start:.2}-{end:.2}秒] {labels}"));
            },
            Err(e) if matches!(e.as_str(),"audio_observer_uncertain"|"audio_observer_silence_inconsistent") => {
                let labels:Vec<_> = w.events.iter().filter(|e| informative(&e.label)
                    && (e.sustained >= 0.55 || e.mean >= 0.60)).take(4)
                    .map(|e|format!("{}（均值 {:.2}，局部峰值 {:.2}）",e.label,e.mean,e.peak)).collect();
                if labels.is_empty() { return None }
                text.push_str(&format!("[实际声音事件 {start:.2}-{end:.2}秒] YAMNet 对原始音频的短时观察为{}。该观察描述窗口内检出的事件。\n",labels.join("、")));
            },
            Err(_) => return None,
        }
    }
    Some(Observation { text, speech:has_speech, frame_observed:true, silent:false })
}

pub(super) async fn refine(path: &FsPath, primary: &Value, sha: &str) -> Option<Observation> {
    let exe = std::env::current_exe().ok()?;
    let script = exe.parent()?.join("tools/audio-events/observe.py");
    let args = ["-I","-B",script.to_str()?,path.to_str()?];
    let (status, output) = bounded_command("/usr/bin/python3",&args,Duration::from_secs(12),96*1024).await.ok()?;
    if status != 0 { return None }
    combine(primary,serde_json::from_slice(&output).ok()?,sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uncertain_audio_requires_concrete_repeated_events_from_the_same_pcm() {
        let p = json!({"version":2,"modelRevision":MODEL_REVISION,"modelSha256":MODEL_SHA,"sampleRate":16000,
            "sourceSha256":"example","windows":[{"startSeconds":0.0,"durationSeconds":10.0,"rms":0.10,
            "events":[{"label":"Speech","score":0.4},{"label":"Noise","score":0.12}]}]});
        let mut value = json!({"modelSha256":MODEL,"sourceSha256":"example","windows":[{"startSeconds":0.0,"durationSeconds":10.0,
            "events":[{"label":"Speech","mean":0.48,"peak":0.96,"sustained":0.83,"at":1.5}]}]});
        let check=|v: &Value| combine(&p,serde_json::from_value(v.clone()).unwrap(),"example");
        let observed=check(&value).unwrap();
        assert!(observed.frame_observed && observed.describe(None).is_err());
        for (field,bad) in [("sourceSha256","different"),("modelSha256","wrong")] {
            let mut invalid=value.clone(); invalid[field]=json!(bad); assert!(check(&invalid).is_none());
        }
        let mut wrong_window=value.clone(); wrong_window["windows"][0]["durationSeconds"]=json!(9.0);
        assert!(check(&wrong_window).is_none());
        value["windows"][0]["events"][0]["sustained"]=json!(0.30);
        assert!(check(&value).is_none());
        value["windows"][0]["events"][0]=json!({"label":"Silence","mean":0.9,"peak":0.99,"sustained":0.95,"at":0.0});
        assert!(check(&value).is_none());
    }
}
