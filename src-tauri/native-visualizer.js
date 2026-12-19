// Native desktop only. No microphone, files, or network transmission.
(() => {
    const invoke=window.__TAURI__?.core?.invoke;
    if (!invoke) return;
    let busy=false, active=false, latest=null, receivedAt=0;
    let enabled=true;
    try { enabled=localStorage.getItem("localbox.nativeVisualizer")!=="off"; } catch (_) {}
    const settings=document.getElementById("visSelect");
    if(settings){
        const row=document.createElement("label");
        row.style.cssText="display:flex;gap:8px;align-items:center;margin:8px 0";
        const toggle=document.createElement("input");
        toggle.type="checkbox";toggle.checked=enabled;
        row.append(toggle,document.createTextNode("Real YouTube audio visualization (Windows, experimental)"));
        settings.parentElement.append(row);
        const note=document.createElement("small");
        note.textContent="Analyzes only LocalBox's process-tree audio locally; no recording or upload. Older Windows versions use the simulated animation.";
        row.after(note);
        toggle.addEventListener("change",()=>{enabled=toggle.checked;try{localStorage.setItem("localbox.nativeVisualizer",enabled?"on":"off");}catch(_){}});
    }
    function wanted(){
        return enabled && !document.hidden && STATE.playbackMode==="youtube" && visualizerShouldRun();
    }
    async function tick(){
        if(busy)return;
        const next=wanted();
        if(!next && !active){latest=null;return;}
        busy=true;active=next;
        try{
            const result=await invoke("native_visualizer",{active:next});
            if(next && wanted() && result?.status==="live" && result.frequency?.length===32 && result.waveform?.length===32){
                latest=result;receivedAt=performance.now();
            }else latest=null;
        }catch(_){latest=null;}
        finally{busy=false;}
    }
    window.localboxNativeSpectrum=()=>wanted() && latest && performance.now()-receivedAt<250?latest:null;
    setInterval(tick,40);
    document.addEventListener("visibilitychange",tick);
})();
