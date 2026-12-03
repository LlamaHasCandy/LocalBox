import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const html=readFileSync(new URL('../main.html',import.meta.url),'utf8');
const script=html.match(/<script>([\s\S]*?)<\/script>/)?.[1];
const start=script?.indexOf('const EQ_BAND_CONFIG = [');
const end=script?.indexOf('async function playActiveIndex(',start);
assert.ok(script && start>=0 && end>start);
const eqSource=script.slice(start,end);
const keys=['62','116','214','397','735','1360','2520','4670','8640','16000'];

function harness(saved={}){
    const nodes=new Map();
    for(const f of keys){
        nodes.set('eq'+f,{value:'0'});
        nodes.set('eq'+f+'Value',{textContent:''});
    }
    const select={value:'custom',options:[{value:'custom'}],
        querySelectorAll:()=>[],appendChild(o){this.options.push(o);}};
    nodes.set('eqPreset',select);nodes.set('eqPresetName',{value:''});
    nodes.set('eqDeletePreset',{disabled:true});
    nodes.set('eqPreamp',{value:'0'});
    nodes.set('eqPreampValue',{textContent:''});
    nodes.set('eqBypass',{checked:false});
    nodes.set('eqAutoHeadroom',{checked:true});
    nodes.set('eqHeadroomStatus',{textContent:''});
    const canvas={getContext:()=>null,dataset:{},addEventListener:()=>{}};
    nodes.set('eqResponseCurve',canvas);
    for(const id of ['eqBassBoost','eqClarity','eqDynamics']){
        nodes.set(id,{value:'0'});
        nodes.set(id+'Value',{textContent:''});
    }
    nodes.set('localAudio',{});nodes.set('localVideo',{});
    const document={getElementById:id=>nodes.get(id)||null};
    const settings={eq:{bass:0,lowMid:0,mid:0,highMid:0,treble:0},
        eqPreset:'custom',...structuredClone(saved)};
    let persistCount=0;
    class Option {constructor(label,value){this.text=label;this.value=value;this.dataset={};}}
    const ctx=vm.createContext({
        STATE:{settings},document,window:{devicePixelRatio:1},Option,console,
        showToast:()=>{},confirm:()=>true,
        persistState:()=>{persistCount++;},
        audioCtx:null,sourceNode:null,videoSourceNode:null,analyser:null,
        eqBandNodes:[],eqBassEnhancer:null,eqClarityEnhancer:null,eqCompressor:null,eqOutputGain:null,
        filterBass:null,filterLowMid:null,filterMid:null,filterHighMid:null,filterTreble:null
    });
    vm.runInContext(eqSource,ctx);
    const exec=s=>vm.runInContext(s,ctx);
    return {ctx,exec,nodes,select,settings,persisted:()=>persistCount};
}

test('complete application inline JavaScript parses',()=>assert.doesNotThrow(()=>new vm.Script(script)));
test('ten independent frequencies mirror reference-style EQ',()=>{
    const h=harness();
    assert.equal(h.exec('EQ_BAND_CONFIG.length'),10);
    assert.equal(h.exec('EQ_BAND_CONFIG[0].frequency'),62);
    assert.equal(h.exec('EQ_BAND_CONFIG[9].frequency'),16000);
});
test('legacy five-band settings migrate without losing bass',()=>{
    const h=harness({eq:{bass:10,lowMid:6,mid:-1,highMid:0,treble:1},eqPreset:'extraBass'});
    h.exec('normalizedEQSettings()');
    assert.equal(h.settings.eq.bass,10);
    assert.equal(h.settings.eq.band62,10);
    assert.equal(h.settings.eq.band214,6);
    assert.equal(h.settings.eq.band735,-1);
    assert.equal(h.settings.eqBandsVersion,2);
    h.exec('normalizedEQSettings()');
    assert.equal(h.settings.eq.band62,10);
});
test('settings migration clamps bad band and effect values',()=>{
    const h=harness({eq:{bass:100,lowMid:-100,mid:'oops',highMid:null,treble:3},
        eqBassBoost:100,eqDynamics:-10,eqPreampDb:11});
    h.exec('normalizedEQSettings()');
    assert.equal(h.settings.eq.band62,15);
    assert.equal(h.settings.eq.band214,-15);
    assert.equal(h.settings.eq.band735,0);
    assert.equal(h.settings.eqBassBoost,10);
    assert.equal(h.settings.eqDynamics,0);
    assert.equal(h.settings.eqPreampDb,0);
});
test('bass boost and auto-headroom maintain a positive low/mid balance',()=>{
    const h=harness();
    h.exec('normalizedEQSettings()');
    assert.equal(h.exec('eqOutputDb()'),0);
    h.settings.eq.band62=8;
    h.settings.eqBassBoost=5;
    const output=h.exec('eqOutputDb()');
    assert.ok(output<0&&output>-14);
    // The bass shelf boosts more than the global attenuation.
    assert.ok(8+5*1.3+output>0);
    h.settings.eqAutoHeadroom=false;
    assert.equal(h.exec('eqOutputDb()'),0);
    h.settings.eqPreampDb=-3;
    assert.equal(h.exec('eqOutputDb()'),-3);
    h.settings.eqBypass=true;
    assert.equal(h.exec('eqOutputDb()'),0);
});
test('individual band and effect edits save accurate values and legacy aliases',()=>{
    const h=harness();
    h.nodes.get('eq62').value='8.5';
    h.nodes.get('eq214').value='3.5';
    h.exec('window.updateEQ()');
    assert.equal(h.settings.eq.band62,8.5);
    assert.equal(h.settings.eq.band214,3.5);
    assert.equal(h.settings.eq.bass,8.5);
    assert.equal(h.nodes.get('eq62Value').textContent,'+8.5 dB');
    h.nodes.get('eqBassBoost').value='7';
    h.nodes.get('eqClarity').value='2';
    h.exec('window.updateEQEffects()');
    assert.equal(h.settings.eqBassBoost,7);
    assert.equal(h.settings.eqClarity,2);
    assert.equal(h.nodes.get('eqBassBoostValue').textContent,'7');
    assert.equal(h.persisted(),2);
});
test('old Bass and Extra Bass preset IDs map to ten filters',()=>{
    const h=harness();
    h.exec("window.applyEQPreset('bass')");
    assert.equal(h.settings.eq.band62,6);
    assert.equal(h.settings.eqBassBoost,3);
    assert.equal(h.settings.eqPreset,'bass');
    h.exec("window.applyEQPreset('extraBass')");
    assert.equal(h.settings.eq.band62,10);
    assert.equal(h.settings.eq.band214,6);
    assert.equal(h.settings.eqBassBoost,5);
    h.exec('window.resetEQ()');
    assert.equal(h.settings.eq.band62,0);
    assert.equal(h.settings.eqBassBoost,0);
    assert.equal(h.settings.eqPreampDb,0);
    assert.equal(h.settings.eqAutoHeadroom,true);
});
test('custom presets preserve ten band gains, enhancements, and preamp',()=>{
    const h=harness();h.exec('normalizedEQSettings()');
    h.settings.eq.band62=4.5;h.settings.eqBassBoost=6;
    h.settings.eqClarity=3;h.settings.eqDynamics=4;h.settings.eqPreampDb=-4;
    h.nodes.get('eqPresetName').value='Deep Mix';
    h.exec('window.saveCustomEQPreset()');
    assert.equal(h.settings.eqPreset,'saved:Deep Mix');
    assert.equal(h.settings.eqSavedPresets['Deep Mix'].band62,4.5);
    assert.equal(h.settings.eqSavedPresets['Deep Mix'].bassBoost,6);
    assert.ok(h.select.options.some(x=>x.text==='Deep Mix'));
    h.settings.eq.band62=0;
    h.exec("window.applyEQPreset('saved:Deep Mix')");
    assert.equal(h.settings.eq.band62,4.5);
    assert.equal(h.settings.eqBassBoost,6);
    assert.equal(h.settings.eqPreampDb,-4);
    h.exec('window.deleteCustomEQPreset()');
    assert.equal(h.settings.eqPreset,'custom');
});
test('old saved custom five-band preset migrates when selected',()=>{
    const h=harness({eqSavedPresets:{'From Old EQ':{bass:8,lowMid:4,mid:0,highMid:0,treble:0,preampDb:-2}}});
    h.exec("window.applyEQPreset('saved:From Old EQ')");
    assert.equal(h.settings.eq.band62,8);
    assert.equal(h.settings.eq.band214,4);
    assert.equal(h.settings.eqPreampDb,-2);
});
test('Web Audio graph connects both audio and video to ten filters plus effects and compressor',async()=>{
    const h=harness();
    class Param{constructor(){this.value=0;}setTargetAtTime(v){this.value=v;}}
    const filters=[],sources=[];
    class FakeCtx{
        constructor(){this.currentTime=0;this.sampleRate=48000;this.destination={};}
        createMediaElementSource(element){
            const n={element,connectedTo:null,connect(target){this.connectedTo=target;}};
            sources.push(n);return n;
        }
        createBiquadFilter(){
            const n={type:'',frequency:{value:0},Q:{value:0},gain:new Param(),
                connect(target){this.connectedTo=target;}};
            filters.push(n);return n;
        }
        createGain(){return {gain:new Param(),connect(target){this.connectedTo=target;}};}
        createDynamicsCompressor(){return {threshold:new Param(),ratio:new Param(),
            knee:{value:0},attack:{value:0},release:{value:0},
            connect(target){this.connectedTo=target;}};}
        createAnalyser(){return {fftSize:0,connect:()=>{}};}
    }
    h.ctx.window.AudioContext=FakeCtx;
    await h.exec('setupWebAudio()');
    assert.equal(filters.length,12);
    assert.equal(sources.length,2);
    assert.equal(sources[0].connectedTo,filters[0]);
    assert.equal(sources[1].connectedTo,filters[0]);
    h.exec('normalizedEQSettings()');
    h.settings.eq.band62=8;
    h.settings.eqBassBoost=6;
    h.exec('applyEQ()');
    assert.equal(filters[0].gain.value,8);
    assert.ok(Math.abs(filters[10].gain.value-7.8)<1e-9);
    assert.ok(h.exec('eqOutputGain.gain.value')<1);
    h.settings.eqBypass=true;
    h.exec('applyEQ()');
    assert.equal(filters[0].gain.value,0);
    assert.equal(filters[10].gain.value,0);
    assert.equal(h.exec('eqOutputGain.gain.value'),1);
    assert.equal(h.exec('eqCompressor.ratio.value'),1);
});
test('existing Google Drive v1 format, settings storage and local-video path preserved',()=>{
    assert.match(html,/format:'localbox-cloud-save', version:1/);
    assert.match(html,/\["lb_settings", STATE\.settings\]/);
    assert.match(html,/STATE\.playbackMode = 'video'[\s\S]*?await setupWebAudio\(\)/);
});
