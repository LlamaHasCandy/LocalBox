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
impl Default for NativeVisualizer {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Inner { deadline: Instant::now(), running:false, frame:VisualFrame::empty("idle"), retry:Instant::now() })))
    }
}
#[tauri::command]
pub fn native_visualizer(state: tauri::State<'_, NativeVisualizer>, active: bool) -> VisualFrame {
    let mut inner = match state.0.lock() { Ok(v)=>v, Err(_)=>return VisualFrame::empty("unavailable") };
    if !active {
        inner.deadline=Instant::now();
        inner.frame=VisualFrame::empty("idle");
        return inner.frame.clone();
    }
    inner.deadline=Instant::now()+Duration::from_millis(900);
    #[cfg(target_os="windows")]
    if !inner.running && Instant::now()>=inner.retry {
        inner.running=true;
        inner.frame=VisualFrame::empty("starting");
        let shared=state.0.clone();
        if std::thread::Builder::new().name("localbox-spectrum".into()).spawn(move || {
            let result=capture(&shared);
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
    inner.frame.clone()
}

#[cfg(target_os="windows")]
fn capture(shared: &Arc<Mutex<Inner>>) -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::{AudioClient,Direction,SampleType,StreamMode,WaveFormat};
    use rustfft::{FftPlanner,num_complex::Complex};
    wasapi::initialize_mta().ok()?;
    let mut client=AudioClient::new_application_loopback_client(std::process::id(),true)?;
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
    let result=(|| -> Result<(),Box<dyn std::error::Error>> {
        loop {
            if Instant::now()>=shared.lock().map_err(|_|"visualizer state")?.deadline { break; }
            let _=event.wait_for_event(30);
            for _ in 0..16 {
                let frames=reader.get_next_packet_size()?.unwrap_or(0) as usize;
                if frames==0 {break;}
                if frames>48000 {return Err("unexpected audio packet".into());}
                bytes.resize(frames*8,0);
                let (count,_)=reader.read_from_device(&mut bytes)?;
                for chunk in bytes[..(count as usize).min(frames)*8].chunks_exact(8) {
                    let a=f32::from_le_bytes(chunk[..4].try_into().unwrap());
                    let b=f32::from_le_bytes(chunk[4..8].try_into().unwrap());
                    let sample=(a+b)*0.5;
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
            if let Ok(mut inner)=shared.lock(){if Instant::now()<inner.deadline{inner.frame=frame;}}
        }
        Ok(())
    })();
    let _=client.stop_stream();
    result
}
