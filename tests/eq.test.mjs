import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const html = readFileSync(new URL('../main.html', import.meta.url), 'utf8');
const script = html.match(/<script>([\s\S]*?)<\/script>/)?.[1];
const start = script?.indexOf('const EQ_BAND_CONFIG = [');
const end = script?.indexOf('async function playActiveIndex(', start);
assert.ok(script && start >= 0 && end > start);
const eqSource = script.slice(start, end);

function createHarness(saved = {}) {
    const nodes = new Map();
    const sliders = ['eqBass','eqLowMid','eqMid','eqHighMid','eqTreble'];
    for (const key of sliders) {
        nodes.set(key,{value:'0'});
        nodes.set(key+'Value',{textContent:''});
    }
    const select = {value:'custom',options:[{value:'custom'}],
        querySelectorAll:()=>[],appendChild(o){this.options.push(o);}};
    nodes.set('eqPreset',select);
    nodes.set('eqPresetName',{value:''});
    nodes.set('eqDeletePreset',{disabled:true});
    nodes.set('eqPreamp',{value:'0'});
    nodes.set('eqPreampValue',{textContent:''});
    nodes.set('eqBypass',{checked:false});
    nodes.set('eqAutoHeadroom',{checked:true});
    nodes.set('eqHeadroomStatus',{textContent:''});
    nodes.set('eqResponseCurve',{getContext:()=>null});
    const document = {getElementById:id=>nodes.get(id)||null};
    const settings = {eq:{bass:0,lowMid:0,mid:0,highMid:0,treble:0},
        eqPreset:'custom', ...structuredClone(saved)};
    let persisted=0;
    class FakeOption {
        constructor(text,value){this.text=text;this.value=value;this.dataset={};}
    }
    const ctx=vm.createContext({
        window:{devicePixelRatio:1},document,Option:FakeOption,
        STATE:{settings},console,
        showToast:()=>{},confirm:()=>true,
        persistState:()=>{persisted++;},
        getComputedStyle:()=>({getPropertyValue:()=> '#1ed760'}),
        audioCtx:null,sourceNode:null,analyser:null,eqOutputGain:null,
        filterBass:null,filterLowMid:null,filterMid:null,filterHighMid:null,filterTreble:null
    });
    vm.runInContext(eqSource,ctx);
    return {ctx,settings,nodes,select,exec:s=>vm.runInContext(s,ctx),persisted:()=>persisted};
}

test('full LocalBox inline application script compiles',()=>{
    assert.doesNotThrow(()=>new vm.Script(script));
});

test('legacy EQ settings default to safe new controls without replacing old band values',()=>{
    const h=createHarness({eq:{bass:6,lowMid:3,mid:0,highMid:0,treble:1},eqPreset:'bass'});
    const actual=h.exec('normalizedEQSettings();');
    assert.equal(actual.eq.bass,6);
    assert.equal(actual.eq.lowMid,3);
    assert.equal(actual.eqPreampDb,0);
    assert.equal(actual.eqAutoHeadroom,true);
    assert.equal(actual.eqBypass,false);
    assert.equal(Object.keys(actual.eqSavedPresets).length,0);
});

test('automatic compensation never increases global output gain',()=>{
    const h=createHarness();
    h.exec('normalizedEQSettings();');
    assert.equal(h.exec('eqOutputDb()'),0);
    h.settings.eq.bass=10;
    h.settings.eq.lowMid=6;
    const out=h.exec('eqOutputDb()');
    assert.ok(out<=-10 && out>=-24, 'Boost compensation should reduce gain');
    h.settings.eqAutoHeadroom=false;
    assert.equal(h.exec('eqOutputDb()'),0);
    h.settings.eqPreampDb=-4.5;
    assert.equal(h.exec('eqOutputDb()'),-4.5);
    h.settings.eqBypass=true;
    assert.equal(h.exec('eqOutputDb()'),0);
    assert.equal(h.exec('eqPreviewDb(60)'),0);
});

test('all numeric EQ settings clamp invalid, excessive, and negative inputs',()=>{
    const h=createHarness({eq:{bass:100,lowMid:-100,mid:'NaN',highMid:null,treble:'12.5'},
        eqPreampDb:500});
    h.exec('normalizedEQSettings();');
    assert.equal(h.settings.eq.bass,15);
    assert.equal(h.settings.eq.lowMid,-15);
    assert.equal(h.settings.eq.mid,0);
    assert.equal(h.settings.eq.treble,12.5);
    assert.equal(h.settings.eqPreampDb,0);
    assert.equal(h.exec('formatEQGain(2.5)'),'+2.5 dB');
});

test('five-band slider edits persist and update precise readouts',()=>{
    const h=createHarness();
    h.nodes.get('eqBass').value='7.5';
    h.nodes.get('eqLowMid').value='2.5';
    h.exec('window.updateEQ()');
    assert.equal(h.settings.eq.bass,7.5);
    assert.equal(h.settings.eq.lowMid,2.5);
    assert.equal(h.settings.eqPreset,'custom');
    assert.equal(h.nodes.get('eqBassValue').textContent,'+7.5 dB');
    assert.equal(h.persisted(),1);
});

test('old named presets remain usable and flat reset restores compensated state',()=>{
    const h=createHarness();
    h.exec("window.applyEQPreset('extraBass')");
    assert.equal(h.settings.eq.bass,10);
    assert.equal(h.settings.eq.lowMid,6);
    assert.equal(h.settings.eqPreset,'extraBass');
    h.settings.eqPreampDb=-8;
    h.settings.eqBypass=true;
    h.settings.eqAutoHeadroom=false;
    h.exec('window.resetEQ()');
    assert.equal(h.settings.eq.bass,0);
    assert.equal(h.settings.eq.treble,0);
    assert.equal(h.settings.eqPreampDb,0);
    assert.equal(h.settings.eqBypass,false);
    assert.equal(h.settings.eqAutoHeadroom,true);
    assert.equal(h.settings.eqPreset,'flat');
});

test('custom saved presets retain dB values and preamp without unsafe HTML insertion',()=>{
    const h=createHarness();
    h.exec("window.applyEQPreset('warm')");
    h.settings.eq.bass=4.5;
    h.settings.eqPreampDb=-6;
    h.nodes.get('eqPresetName').value='My Warm Mix';
    h.exec('window.saveCustomEQPreset()');
    assert.equal(h.settings.eqPreset,'saved:My Warm Mix');
    assert.equal(h.settings.eqSavedPresets['My Warm Mix'].bass,4.5);
    assert.equal(h.settings.eqSavedPresets['My Warm Mix'].preampDb,-6);
    assert.ok(h.select.options.some(x=>x.text==='My Warm Mix'));
    h.settings.eq.bass=0;
    h.exec("window.applyEQPreset('saved:My Warm Mix')");
    assert.equal(h.settings.eq.bass,4.5);
    h.exec('window.deleteCustomEQPreset()');
    assert.equal(h.settings.eqPreset,'custom');
    assert.equal(Object.keys(h.settings.eqSavedPresets).length,0);
});

test('bypass and preamp are applied by Web Audio node, not simulated by volume slider',async()=>{
    const h=createHarness();
    class Param {
        constructor(){this.value=0;}
        setTargetAtTime(value){this.value=value;}
    }
    const created=[];
    class FakeAudioContext {
        constructor(){this.currentTime=0;this.sampleRate=48000;this.destination={};}
        createMediaElementSource(){return {connect:target=>{this.sourceConnectedTo=target;}};}
        createBiquadFilter(){
            const n={type:'',frequency:{value:0},Q:{value:0},gain:new Param(),
                connect:target=>{n.connectedTo=target;}};
            created.push(n);return n;
        }
        createAnalyser(){return {fftSize:0,connect:()=>{}};}
        createGain(){return {gain:new Param(),connect:()=>{}};}
    }
    h.ctx.window.AudioContext=FakeAudioContext;
    h.nodes.set('localAudio',{});
    await h.exec('setupWebAudio()');
    assert.equal(created.length,5);
    h.settings.eq.bass=12;
    h.settings.eq.lowMid=6;
    h.exec('applyEQ()');
    assert.equal(created[0].gain.value,12);
    assert.ok(h.exec('eqOutputGain.gain.value')<1);
    h.settings.eqBypass=true;
    h.exec('applyEQ()');
    assert.equal(created[0].gain.value,0);
    assert.equal(created[1].gain.value,0);
    assert.equal(h.exec('eqOutputGain.gain.value'),1);
});

test('EQ settings are saved with existing LocalBox settings rather than a new origin-wide key',()=>{
    assert.match(html,/\\["lb_settings", STATE\.settings\\]/);
    assert.match(html,/eqSavedPresets/);
    assert.match(html,/next\.eqPreampDb = clampEQ/);
    assert.match(html,/format:'localbox-cloud-save', version:1/);
});
