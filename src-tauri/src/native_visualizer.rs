use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, serde::Serialize)]
pub struct VisualFrame {
    pub frequency: Vec<u8>,
    pub waveform: Vec<u8>,
    pub status: &'static str,
}
impl VisualFrame {
    fn empty(status: &'static str) -> Self {
        Self { frequency: vec![0;32], waveform: vec![128;32], status }
    }
}
struct Inner {
    deadline: Instant,
    running: bool,
    frame: VisualFrame,
    retry: Instant,
}
pub struct NativeVisualizer(Arc<Mutex<Inner>>);

#[cfg(target_os="windows")]
async fn browser_pid(window: &tauri::WebviewWindow) -> Result<u32,String> {
    let (tx,rx)=tauri::async_runtime::channel(1);
    window.with_webview(move |view| {
        let result=unsafe {
            view.controller().CoreWebView2().and_then(|core| {
                let mut pid=0u32;
                core.BrowserProcessId(&mut pid)?;
                Ok(pid)
            })
        }.map_err(|e|e.to_string()).and_then(|pid|if pid==0 {Err("WebView2 browser PID unavailable".into())}else{Ok(pid)});
        let _=tx.try_send(result);
    }).map_err(|e|e.to_string())?;
    let mut rx=rx;
    rx.recv().await.ok_or_else(||"WebView2 callback dropped".to_string())?
}
impl Default for NativeVisualizer {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Inner { deadline: Instant::now(), running:false, frame:VisualFrame::empty("idle"), retry:Instant::now() })))
    }
}
#[tauri::command]
pub async fn native_visualizer(window: tauri::WebviewWindow, state: tauri::State<'_, NativeVisualizer>, active: bool) -> Result<VisualFrame, String> {
    if window.label() != "main" { return Ok(VisualFrame::empty("unavailable")); }
    #[cfg(target_os="windows")]
    let target_pid = {
        let need_pid=state.0.lock().map(|inner|active && !inner.running && Instant::now()>=inner.retry).unwrap_or(false);
        if need_pid {
            match browser_pid(&window).await {
                Ok(pid)=>Some(pid),
                Err(e)=>{
                    eprintln!("[Visualizer] Cannot resolve LocalBox WebView2 PID: {e}");
                    if let Ok(mut inner)=state.0.lock(){inner.retry=Instant::now()+Duration::from_secs(5);inner.frame=VisualFrame::empty("unavailable");}
                    return Ok(VisualFrame::empty("unavailable"));
                }
            }
        } else {None}
    };
    let mut inner = match state.0.lock() { Ok(v)=>v, Err(_)=>return Ok(VisualFrame::empty("unavailable")) };
    if !active {
        inner.deadline=Instant::now();
        inner.frame=VisualFrame::empty("idle");
        return Ok(inner.frame.clone());
    }
    inner.deadline=Instant::now()+Duration::from_millis(900);
    #[cfg(target_os="windows")]
    if let Some(pid)=target_pid.filter(|_| !inner.running && Instant::now()>=inner.retry) {
        inner.running=true;
        inner.frame=VisualFrame::empty("starting");
        let shared=state.0.clone();
        if std::thread::Builder::new().name("localbox-spectrum".into()).spawn(move || {
            let result=capture(&shared,pid);
            if let Ok(mut inner)=shared.lock() {
                inner.running=false;
                inner.retry=Instant::now()+if result.is_ok(){Duration::ZERO}else{Duration::from_secs(5)};
                inner.frame=VisualFrame::empty(if result.is_ok() {"idle"} else {"unavailable"});
            }
            if let Err(e)=result { eprintln!("[Visualizer] Process loopback unavailable: {e}"); }
        }).is_err() {
            inner.running=false;
            inner.retry=Instant::now()+Duration::from_secs(5);
            inner.frame=VisualFrame::empty("unavailable");
        }
    }
    #[cfg(not(target_os="windows"))]
    { inner.frame=VisualFrame::empty("unavailable"); }
    Ok(inner.frame.clone())
}

#[cfg(target_os="windows")]
fn capture(shared: &Arc<Mutex<Inner>>, target_pid:u32) -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::{AudioClient,Direction,SampleType,StreamMode,WaveFormat};
    use rustfft::{FftPlanner,num_complex::Complex};
    eprintln!("[Visualizer] Starting capture: host_pid={} webview_browser_pid={} include_children=true", std::process::id(),target_pid);
    wasapi::initialize_mta().ok()?;
    let mut client=AudioClient::new_application_loopback_client(target_pid,true)?;
    let format=WaveFormat::new(32,32,SampleType::Float,48000,2,None);
    client.initialize_client(&format,Direction::Capture,StreamMode::EventsShared { autoconvert:true,buffer_duration_hns:200000 },None)?;
    let event=client.set_get_eventhandle()?;
    let reader=client.get_audiocaptureclient()?;
    let mut bytes=Vec::new();
    const N:usize=2048;
    let mut ring=[0f32;N];
    let mut cursor=0usize;
    let mut fftbuf=vec![Complex::new(0f32,0f32);N];
    let fft=FftPlanner::<f32>::new().plan_fft_forward(N);
    let mut scratch=vec![Complex::new(0f32,0f32);fft.get_inplace_scratch_len()];
    let window:Vec<f32>=(0..N).map(|i|0.5-0.5*(std::f32::consts::TAU*i as f32/(N-1) as f32).cos()).collect();
    let mut last=Instant::now();
    let mut last_audio=Instant::now();
    let mut previous=[0f32;32];
    client.start_stream()?;
    eprintln!("[Visualizer] Stream started: requested 48000 Hz, stereo, float32");
    let mut report_at=Instant::now();
    let mut packets=0u64;
    let mut samples=0u64;
    let mut invalid=0u64;
    let mut channel_peak=0f32;
    let mut mono_peak=0f32;
    let mut fft_peak=0u8;
    let mut wait_errors=0u64;
    let result=(|| -> Result<(),Box<dyn std::error::Error>> {
        loop {
            if Instant::now()>=shared.lock().map_err(|_|"visualizer state")?.deadline { break; }
            if event.wait_for_event(30).is_err(){wait_errors+=1;}
            for _ in 0..16 {
                let frames=reader.get_next_packet_size()?.unwrap_or(0) as usize;
                if frames==0 {break;}
                if frames>48000 {return Err("unexpected audio packet".into());}
                bytes.resize(frames*8,0);
                bytes.fill(0);
                let (count,_)=reader.read_from_device(&mut bytes)?;
                packets+=1;
                samples+=(count as usize).min(frames) as u64;
                for chunk in bytes[..(count as usize).min(frames)*8].chunks_exact(8) {
                    let a=f32::from_le_bytes(chunk[..4].try_into().unwrap());
                    let b=f32::from_le_bytes(chunk[4..8].try_into().unwrap());
                    if a.is_finite() && b.is_finite() {channel_peak=channel_peak.max(a.abs()).max(b.abs());}else{invalid+=1;}
                    let sample=(a+b)*0.5;
                    if sample.is_finite(){mono_peak=mono_peak.max(sample.abs());}
                    ring[cursor]=if sample.is_finite(){sample.clamp(-1.,1.)}else{0.};
                    cursor=(cursor+1)%N;
                }
                if count>0 {last_audio=Instant::now();}
            }
            if last.elapsed()<Duration::from_millis(40){continue;}
            last=Instant::now();
            if last_audio.elapsed()>Duration::from_millis(100) {ring.fill(0.);}
            for i in 0..N {fftbuf[i]=Complex::new(ring[(cursor+i)%N]*window[i],0.);}
            fft.process_with_scratch(&mut fftbuf,&mut scratch);
            let mut frame=VisualFrame::empty("live");
            for i in 0..32 {
                let lo=(512f32.powf(i as f32/32.)).floor() as usize;
                let hi=(512f32.powf((i+1) as f32/32.).ceil() as usize).max(lo+1);
                let peak=fftbuf[lo..hi.min(N/2)].iter().map(|x|x.norm()*4./N as f32).fold(0f32,f32::max);
                let scaled=((20.*peak.max(1e-6).log10()+70.)/70.).clamp(0.,1.)*255.;
                previous[i]=scaled.max(previous[i]*0.72);
                frame.frequency[i]=previous[i] as u8;
                frame.waveform[i]=(128.+127.*ring[(cursor+i*N/32)%N]).clamp(0.,255.) as u8;
            }
            fft_peak=fft_peak.max(frame.frequency.iter().copied().max().unwrap_or(0));
            if report_at.elapsed()>=Duration::from_secs(1){
                eprintln!("[Visualizer] elapsed_ms={} packets={} frames={} channel_peak={:.6} mono_peak={:.6} fft_peak={} nonfinite={} wait_errors={}",report_at.elapsed().as_millis(),packets,samples,channel_peak,mono_peak,fft_peak,invalid,wait_errors);
                report_at=Instant::now();packets=0;samples=0;channel_peak=0.;mono_peak=0.;fft_peak=0;invalid=0;wait_errors=0;
            }
            if let Ok(mut inner)=shared.lock(){if Instant::now()<inner.deadline{inner.frame=frame;}}
        }
        Ok(())
    })();
    let _=client.stop_stream();
    eprintln!("[Visualizer] Capture stopped");
    result
}
