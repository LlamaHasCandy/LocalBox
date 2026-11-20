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

async function verify(name,engine) {
    const browser=await engine.launch({headless:true});
    const context=await browser.newContext();
    await context.route('https://accounts.google.com/**',route=>route.abort());
    const page=await context.newPage();
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    const result={browser:name,version:browser.version(),passed:[],failed:[]};
    async function test(title,action) {
        try {await action();result.passed.push(title);}
        catch(e){result.failed.push({test:title,error:String(e.stack||e)});}
    }
    try {
        await page.goto(url,{waitUntil:'domcontentloaded'});
        await page.evaluate(()=>window.nav('settings'));
        await test('EQ controls, sliders and curve render',async()=>{
            await page.locator('#eqResponseCurve').waitFor({state:'visible'});
            assert.equal(await page.locator('.eq-fader').count(),5);
            const dims=await page.locator('#eqResponseCurve').evaluate(c=>[c.width,c.height,c.getContext('2d')!==null]);
            assert.ok(dims[0]>200 && dims[1]>100 && dims[2]);
            for(const id of ['eqPreamp','eqBypass','eqAutoHeadroom','eqPresetName'])
                assert.equal(await page.locator('#'+id).count(),1);
        });
        await test('Legacy Bass preset activates gain controls and automatic headroom',async()=>{
            await page.locator('#eqPreset').selectOption('bass');
            assert.equal(await page.locator('#eqBassValue').textContent(),'+6.0 dB');
            assert.equal(await page.locator('#eqLowMidValue').textContent(),'+3.0 dB');
            const state=await page.evaluate(()=>({bass:STATE.settings.eq.bass,auto:STATE.settings.eqAutoHeadroom}));
            assert.equal(state.bass,6);assert.equal(state.auto,true);
            assert.match(await page.locator('#eqHeadroomStatus').textContent(),/Output gain: -/);
        });
        await test('Precise slider and preamp values persist across reload',async()=>{
            await page.evaluate(()=>{
                const bass=document.getElementById('eqBass');
                bass.value='8.5'; bass.dispatchEvent(new Event('input',{bubbles:true}));
                const preamp=document.getElementById('eqPreamp');
                preamp.value='-5.5'; preamp.dispatchEvent(new Event('input',{bubbles:true}));
            });
            assert.equal(await page.locator('#eqBassValue').textContent(),'+8.5 dB');
            assert.equal(await page.locator('#eqPreampValue').textContent(),'-5.5 dB');
            await page.reload({waitUntil:'domcontentloaded'});
            await page.evaluate(()=>window.nav('settings'));
            assert.equal(await page.locator('#eqBassValue').textContent(),'+8.5 dB');
            assert.equal(await page.locator('#eqPreampValue').textContent(),'-5.5 dB');
            assert.equal(await page.locator('#eqPreset').inputValue(),'custom');
        });
        await test('Named custom EQ preset saved, applied, and restored after reload',async()=>{
            await page.locator('#eqPresetName').fill('My test EQ');
            await page.getByRole('button',{name:'Save preset'}).click();
            assert.equal(await page.locator('#eqPreset').inputValue(),'saved:My test EQ');
            await page.reload({waitUntil:'domcontentloaded'});
            await page.evaluate(()=>window.nav('settings'));
            assert.equal(await page.locator('#eqPreset').inputValue(),'saved:My test EQ');
            await page.locator('#eqPreset').selectOption('flat');
            assert.equal(await page.locator('#eqBassValue').textContent(),'0.0 dB');
            await page.locator('#eqPreset').selectOption('saved:My test EQ');
            assert.equal(await page.locator('#eqBassValue').textContent(),'+8.5 dB');
        });
        await test('Bypass and reset work, Web Audio graph initializes',async()=>{
            await page.locator('#eqBypass').check();
            assert.match(await page.locator('#eqHeadroomStatus').textContent(),/bypassed/);
            assert.equal(await page.evaluate(()=>eqOutputDb()),0);
            await page.evaluate(async()=>{await setupWebAudio();});
            const connected=await page.evaluate(()=>Boolean(
                audioCtx && sourceNode && eqOutputGain && analyser &&
                filterBass && filterLowMid && filterMid && filterHighMid && filterTreble
            ));
            assert.equal(connected,true);
            await page.getByRole('button',{name:'Reset EQ to flat'}).click();
            assert.equal(await page.locator('#eqBassValue').textContent(),'0.0 dB');
            assert.equal(await page.locator('#eqBypass').isChecked(),false);
            assert.equal(await page.locator('#eqAutoHeadroom').isChecked(),true);
            assert.equal(await page.locator('#eqPreset').inputValue(),'flat');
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
