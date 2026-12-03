import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { chromium, firefox } from 'playwright';

const html = readFileSync(new URL('../main.html', import.meta.url));
const server = createServer((_req,res)=>{
    res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});
    res.end(html);
});
await new Promise(ok=>server.listen(0,'127.0.0.1',ok));
const url = 'http://127.0.0.1:' + server.address().port;
const results=[];
function makeWav(sampleCount=16000){
    const b=Buffer.alloc(44+sampleCount*2);
    b.write('RIFF',0);b.writeUInt32LE(b.length-8,4);b.write('WAVEfmt ',8);
    b.writeUInt32LE(16,16);b.writeUInt16LE(1,20);b.writeUInt16LE(1,22);
    b.writeUInt32LE(24000,24);b.writeUInt32LE(48000,28);
    b.writeUInt16LE(2,32);b.writeUInt16LE(16,34);
    b.write('data',36);b.writeUInt32LE(sampleCount*2,40);
    for(let i=0;i<sampleCount;i++)b.writeInt16LE(Math.round(Math.sin(i/10)*2600),44+i*2);
    return b;
}

async function verify(name,engine) {
    const browser=await engine.launch({headless:true});
    const context=await browser.newContext();
    await context.route('https://accounts.google.com/**',route=>route.abort());
    const page=await context.newPage();
    page.setDefaultTimeout(8000);
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    const result={browser:name,version:browser.version(),passed:[],failed:[]};
    async function test(title,action) {
        try {await action();result.passed.push(title);}
        catch(e){result.failed.push({test:title,error:String(e.stack||e)});}
    }
    try {
        await page.goto(url,{waitUntil:'domcontentloaded'});
        await page.waitForFunction(()=>window.localBoxReady === true,null,{timeout:15000});
        await page.evaluate(()=>window.nav('settings'));
        await test('EQ controls, sliders and curve render',async()=>{
            await page.locator('#eqResponseCurve').waitFor({state:'visible'});
            assert.equal(await page.locator('.eq-fader').count(),10);
            const dims=await page.locator('#eqResponseCurve').evaluate(c=>[c.width,c.height,c.getContext('2d')!==null]);
            assert.ok(dims[0]>200 && dims[1]>100 && dims[2]);
            for(const id of ['eqPreamp','eqBypass','eqAutoHeadroom','eqPresetName','eqBassBoost','eqClarity','eqDynamics'])
                assert.equal(await page.locator('#'+id).count(),1);
        });
        await test('Legacy Bass preset activates gain controls and automatic headroom',async()=>{
            await page.locator('#eqPreset').selectOption('bass');
            assert.equal(await page.locator('#eq62Value').textContent(),'+6.0 dB');
            assert.equal(await page.locator('#eq214Value').textContent(),'+3.0 dB');
            assert.equal(await page.locator('#eqBassBoostValue').textContent(),'3');
            const state=await page.evaluate(()=>JSON.parse(localStorage.getItem('lb_settings')));
            assert.equal(state.eq.band62,6);assert.equal(state.eqAutoHeadroom,true);
            assert.match(await page.locator('#eqHeadroomStatus').textContent(),/Output trim: -/);
        });
        await test('Precise slider and preamp values persist across reload',async()=>{
            await page.evaluate(()=>{
                const bass=document.getElementById('eq62');
                bass.value='8.5'; bass.dispatchEvent(new Event('input',{bubbles:true}));
                const preamp=document.getElementById('eqPreamp');
                preamp.value='-5.5'; preamp.dispatchEvent(new Event('input',{bubbles:true}));
            });
            assert.equal(await page.locator('#eq62Value').textContent(),'+8.5 dB');
            assert.equal(await page.locator('#eqPreampValue').textContent(),'-5.5 dB');
            await page.reload({waitUntil:'domcontentloaded'});
            await page.waitForFunction(()=>window.localBoxReady === true,null,{timeout:15000});
            await page.evaluate(()=>window.nav('settings'));
            assert.equal(await page.locator('#eq62Value').textContent(),'+8.5 dB');
            assert.equal(await page.locator('#eqPreampValue').textContent(),'-5.5 dB');
            assert.equal(await page.locator('#eqPreset').inputValue(),'custom');
        });
        await test('Named custom EQ preset saved, applied, and restored after reload',async()=>{
            await page.locator('#eqPresetName').fill('My test EQ');
            await page.getByRole('button',{name:'Save preset'}).click();
            assert.equal(await page.locator('#eqPreset').inputValue(),'saved:My test EQ');
            await page.reload({waitUntil:'domcontentloaded'});
            await page.waitForFunction(()=>window.localBoxReady === true,null,{timeout:15000});
            await page.evaluate(()=>window.nav('settings'));
            assert.equal(await page.locator('#eqPreset').inputValue(),'saved:My test EQ');
            await page.locator('#eqPreset').selectOption('flat');
            assert.equal(await page.locator('#eq62Value').textContent(),'0.0 dB');
            await page.locator('#eqPreset').selectOption('saved:My test EQ');
            assert.equal(await page.locator('#eq62Value').textContent(),'+8.5 dB');
        });
        await test('Bypass and reset work without losing preset compatibility',async()=>{
            await page.locator('#eqBypass').check();
            assert.match(await page.locator('#eqHeadroomStatus').textContent(),/bypassed/);
            assert.match(await page.locator('#eqHeadroomStatus').textContent(),/bypassed/);
            await page.getByRole('button',{name:'Reset EQ to flat'}).click();
            assert.equal(await page.locator('#eq62Value').textContent(),'0.0 dB');
            assert.equal(await page.locator('#eqBypass').isChecked(),false);
            assert.equal(await page.locator('#eqAutoHeadroom').isChecked(),true);
            assert.equal(await page.locator('#eqPreset').inputValue(),'flat');
        });
        await test('Bass boost and frequency curve respond to direct manipulation',async()=>{
            await page.evaluate(()=>{
                const el=document.getElementById('eqBassBoost');
                el.value='7';el.dispatchEvent(new Event('input',{bubbles:true}));
                const cl=document.getElementById('eqClarity');
                cl.value='2';cl.dispatchEvent(new Event('input',{bubbles:true}));
            });
            assert.equal(await page.locator('#eqBassBoostValue').textContent(),'7');
            assert.equal(await page.locator('#eqClarityValue').textContent(),'2');
            await page.locator('#eqResponseCurve').scrollIntoViewIfNeeded();
            const box=await page.locator('#eqResponseCurve').boundingBox();
            assert.ok(box&&box.width>250);
            await page.mouse.move(box.x+37,box.y+box.height*.26);
            await page.mouse.down();
            await page.mouse.move(box.x+37,box.y+box.height*.13,{steps:4});
            await page.mouse.up();
            const actual=Number(await page.locator('#eq62').inputValue());
            assert.ok(actual>=8,'Graph drag must change 62 Hz gain: '+actual);
        });
        await test('Real Web Audio path boosts 62 Hz more than 1 kHz',async()=>{
            await page.evaluate(()=>window.nav('home'));
            await page.locator('#fileUpload').setInputFiles({
                name:'test-tone.wav',mimeType:'audio/wav',buffer:makeWav()
            });
            await page.locator('#trackList .track-row').first().click();
            await page.waitForFunction(()=>window.localBoxEQDiagnostics?.().ready===true,null,{timeout:12000});
            await page.waitForFunction(()=>window.localBoxEQDiagnostics?.().bassRelativeDb>5,null,{timeout:12000});
            await page.evaluate(()=>window.nav('settings'));
            const dsp=await page.evaluate(()=>window.localBoxEQDiagnostics());
            assert.equal(dsp.bands,10);
            assert.equal(dsp.localAudio,true);
            assert.equal(dsp.localVideo,true);
            assert.ok(dsp.bassRelativeDb>5,'Bass shelf low frequency relative to midrange: '+dsp.bassRelativeDb);
            assert.match(await page.locator('#eqEngineStatus').textContent(),/processing active/i);
        });
        await test('No uncaught application exceptions',async()=>assert.deepEqual(errors,[]));
    } catch(e) {
        result.failed.push({test:'Browser setup',error:String(e.stack||e)});
    } finally {
        await context.close();
        await browser.close();
    }
    results.push(result);
    console.log(JSON.stringify(result,null,2));
}
try {
    await verify('Chromium',chromium);
    await verify('Firefox',firefox);
} finally {
    await new Promise(ok=>server.close(ok));
}
console.log('LOCALBOX_EQ_ACCEPTANCE_RESULTS='+JSON.stringify(results));
if(results.some(r=>r.failed.length))process.exitCode=1;
