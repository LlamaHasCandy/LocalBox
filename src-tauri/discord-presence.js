
// Desktop-only integration. Consent is device-local and excluded from library backups.
(() => {
    const invoke = window.__TAURI__?.core?.invoke;
    const settings = document.getElementById("settingsView");
    if (!invoke || !settings) return;
    const consentKey = "localbox.desktop.rpc.consent.v1";
    const artKey = "localbox.desktop.rpc.artwork.v1";
    const getPreference = key => { try { return localStorage.getItem(key); } catch (_) { return null; } };
    const setPreference = (key,value) => { try { localStorage.setItem(key,value); } catch (_) {} };
    const section = document.createElement("section");
    section.innerHTML = '<h3>Discord Rich Presence</h3><div class="form-group" style="flex-direction:row;align-items:center;gap:12px"><input type="checkbox" id="lbDiscordRPC"><label for="lbDiscordRPC">Share listening activity on Discord</label></div><small style="color:var(--text-sub)">Optional. Shares your current listening information with Discord according to your Discord privacy settings.</small><details style="margin-top:12px"><summary>Advanced Settings</summary><div class="form-group" style="flex-direction:row;align-items:center;gap:12px;margin-top:10px"><input type="checkbox" id="lbDiscordArtwork"><label for="lbDiscordArtwork">Share cover artwork</label></div><small style="color:var(--text-sub)">Currently uses public YouTube thumbnails only. Local artwork stays on your device; no artwork proxy is enabled.</small></details><p id="lbDiscordStatus" role="status" style="color:var(--text-sub)">Disabled</p>';
    settings.prepend(section);
    const toggle = section.querySelector("#lbDiscordRPC");
    const artwork = section.querySelector("#lbDiscordArtwork");
    const status = section.querySelector("#lbDiscordStatus");
    let enabled = getPreference(consentKey) === "enabled";
    let artworkEnabled = getPreference(artKey) !== "off";
    let busy = false, pending = false, pendingForce = false, last = null, lastSent = 0;
    let retryAt = 0, failures = 0, timer = null, eventTimer = null, seekUntil = 0;
    toggle.checked = enabled; artwork.checked = artworkEnabled; artwork.disabled = !enabled;
    function snapshot() {
        const song = STATE.songs.find(s => s.id === STATE.activeId);
        const mode = STATE.playbackMode;
        const media = mode === "local" ? document.getElementById("localAudio") : mode === "video" ? document.getElementById("localVideo") : null;
        let playing = !!(enabled && song && STATE.isPlaying);
        if (mode === "youtube") {
            try { playing = playing && !!ytPlayer && ytPlayer.getPlayerState() === 1; } catch (_) { playing = false; }
        } else playing = playing && !!media && !media.paused && !media.ended && !!media.src && media.src === currentObjectURL;
        const empty = {enabled:false,keepConnected:enabled,artworkUrl:null,title:"",artist:"",album:"",winter:false,start:null,end:null};
        if (!playing) return {payload:empty,track:null};
        const m = getMeta(song), now = Math.floor(Date.now()/1000);
        const {current:position,duration} = readPlaybackClock();
        const valid = Number.isFinite(position) && Number.isFinite(duration) && duration > position;
        const url = artworkEnabled && mode === "youtube" && YOUTUBE_ID_RE.test(song.videoId || "") ? "https://img.youtube.com/vi/" + song.videoId + "/hqdefault.jpg" : null;
        return {track:song.id,payload:{enabled:true,keepConnected:true,artworkUrl:url,title:m.title,artist:m.artist,album:m.album,winter:STATE.settings.theme==="winter",start:valid ? now-Math.floor(position) : null,end:valid ? now+Math.ceil(duration-position) : null}};
    }
    function same(a,b) {
        if (!a || !b || a.track !== b.track) return false;
        const x=a.payload,y=b.payload;
        return ["enabled","keepConnected","artworkUrl","title","artist","album","winter"].every(k=>x[k]===y[k]) &&
            (x.start===y.start || (x.start!==null && y.start!==null && Math.abs(x.start-y.start)<=1)) &&
            (x.end===y.end || (x.end!==null && y.end!==null && Math.abs(x.end-y.end)<=1));
    }
    async function sync(force=false) {
        if (busy) { pending=true; pendingForce=pendingForce||force; return; }
        const snap=snapshot(), p=snap.payload, now=Date.now();
        if (now<retryAt && enabled && p.enabled) return;
        if (p.enabled && now<seekUntil && !force) return;
        if (!force && same(snap,last) && (!p.enabled || now-lastSent<30000)) return;
        if (p.enabled && !force && now-lastSent<1000) return;
        busy=true;
        try {
            await invoke("discord_presence",p);
            last=snap; lastSent=Date.now(); failures=0; retryAt=0;
            status.textContent = !enabled ? "Disabled" : p.enabled ? "Listening activity sent to Discord" : "Enabled — waiting for playback";
        } catch(error) {
            last=null; failures++; retryAt=Date.now()+Math.min(60000,2000*Math.pow(2,Math.min(5,failures-1)));
            status.textContent=enabled ? "Discord unavailable — retrying" : "Could not clear activity";
        } finally {
            busy=false;
            if(pending){const forceNext=pendingForce;pending=false;pendingForce=false;void sync(forceNext);}
        }
    }
    function schedule(force=false, delay=100) {
        if(!enabled) return;
        clearTimeout(eventTimer);
        const wait = Math.max(delay, seekUntil-Date.now());
        eventTimer=setTimeout(()=>{eventTimer=null;void sync(force);},wait);
    }
    function configureTimer() {
        if(timer!==null)clearInterval(timer);
        timer=enabled?setInterval(()=>void sync(),2000):null;
    }
    toggle.addEventListener("change",async()=>{
        const requested=toggle.checked;
        if(requested && !enabled) {
            toggle.disabled=true;
            let accepted=false;
            try {
                accepted=await localBoxDialog("confirm","LocalBox Music shares your current song title, artist, album, playback progress and public YouTube cover artwork with Discord. Your audio files and music library will not be uploaded. You can disable cover artwork sharing in Advanced Settings without disabling Rich Presence.","",{title:"Enable Discord Rich Presence?",submit:"Enable",safeFocus:true});
            } finally { toggle.disabled=false; }
            if(!accepted){toggle.checked=false;return;}
        }
        enabled=requested;
        setPreference(consentKey,enabled?"enabled":"off");
        artwork.disabled=!enabled;
        clearTimeout(eventTimer);retryAt=0;failures=0;
        configureTimer();void sync(true);
    });
    artwork.addEventListener("change",()=>{
        artworkEnabled=artwork.checked;setPreference(artKey,artworkEnabled?"on":"off");void sync(true);
    });
    document.addEventListener("lbm-playback-state",()=>schedule());
    document.addEventListener("lbm-playback-seek",()=>{seekUntil=Date.now()+400; schedule(true,400);});
    for(const id of ["localAudio","localVideo"]){
        const media=document.getElementById(id);
        for(const event of ["playing","pause","ended","loadedmetadata"])media?.addEventListener(event,()=>schedule());
        media?.addEventListener("seeked",()=>schedule(true));
    }
    document.getElementById("themeSelect")?.addEventListener("change",()=>schedule());
    document.addEventListener("visibilitychange",()=>{if(!document.hidden)schedule();});
    configureTimer();
    if(enabled){status.textContent="Enabled — waiting for playback";void sync();}
})();
