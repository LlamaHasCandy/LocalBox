
// Desktop-only Rich Presence; stays inside the existing playback closure.
(() => {
    const invoke = window.__TAURI__?.core?.invoke;
    const settings = document.getElementById("settingsView");
    if (!invoke || !settings) return;
    const section = document.createElement("section");
    section.innerHTML = '<h3>Discord Rich Presence</h3><div class="form-group" style="flex-direction:row;align-items:center;gap:12px"><input type="checkbox" id="lbDiscordRPC"><label for="lbDiscordRPC">Share listening activity on Discord</label></div><small style="color:var(--text-sub)">Off by default. When enabled, Discord can display your current song, artist, album and playback time to others according to your Discord privacy settings. No audio files are sent.</small><p id="lbDiscordStatus" role="status" style="color:var(--text-sub)">Disabled</p>';
    settings.prepend(section);
    const toggle = section.querySelector("input");
    const status = section.querySelector("#lbDiscordStatus");
    // Explicit opt-in each app session; never restore from a library backup.
    let enabled = false, busy = false, last = "", lastSent = 0, timer = null, pending = false;
    function snapshot() {
        const song = STATE.songs.find(s => s.id === STATE.activeId);
        const media = STATE.playbackMode === "local" ? document.getElementById("localAudio") : STATE.playbackMode === "video" ? document.getElementById("localVideo") : null;
        if (!enabled || !song || !media || media.paused || media.ended || !media.src || !STATE.isPlaying) return {enabled:false,title:"",artist:"",album:"",winter:false,start:null,end:null};
        const m = getMeta(song);
        const now = Math.floor(Date.now()/1000);
        const position = media.currentTime, duration = media.duration;
        const valid = Number.isFinite(position) && Number.isFinite(duration) && duration > position;
        return {enabled:true,title:m.title,artist:m.artist,album:m.album,winter:STATE.settings.theme==="winter",start:valid ? now-Math.floor(position) : null,end:valid ? now+Math.ceil(duration-position) : null};
    }
    async function sync(force=false) {
        if (busy) { pending = pending || force; return; }
        const p = snapshot();
        const key = JSON.stringify([p.enabled,p.title,p.artist,p.album,p.winter,p.start===null?null:Math.round(p.start/5)]);
        const now = Date.now();
        if (!force && key===last && (!p.enabled || now-lastSent<30000)) return;
        if (!force && p.enabled && now-lastSent<5000) return;
        busy = true;
        try {
            await invoke("discord_presence",p);
            last=key; lastSent=Date.now();
            status.textContent = !enabled ? "Disabled" : p.enabled ? "Listening activity sent to Discord" : "Enabled — waiting for local playback";
        } catch(error) {
            last=""; lastSent=Date.now();
            status.textContent = enabled ? "Discord unavailable — retrying" : "Could not clear activity";
        } finally {
            busy=false;
            if(pending){pending=false;void sync(true);}
        }
    }
    toggle.addEventListener("change",()=>{
        enabled=toggle.checked;
        if(timer!==null){clearInterval(timer);timer=null;}
        if(enabled){timer=setInterval(()=>void sync(),5000);}
        void sync(true);
    });
    for(const id of ["localAudio","localVideo"]){
        const media=document.getElementById(id);
        for(const event of ["play","pause","ended","seeked"]) media?.addEventListener(event,()=>{if(enabled) setTimeout(()=>void sync(),100);});
    }
})();
