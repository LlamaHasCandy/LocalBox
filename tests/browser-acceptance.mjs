import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { mkdtemp, rm } from 'node:fs/promises';
import path from 'node:path';
import { chromium, firefox } from 'playwright';

const html = readFileSync(new URL('../main.html', import.meta.url));
const server = createServer((req, res) => {
    if (req.url === '/seed') {
        res.writeHead(200, {'Content-Type':'text/html'});
        res.end('<!doctype html><title>Disposable LocalBox test origin</title>');
    } else {
        res.writeHead(200, {'Content-Type':'text/html; charset=utf-8'});
        res.end(html);
    }
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const origin = 'http://127.0.0.1:' + server.address().port;
const results = [];

function waveBuffer(sampleCount = 24000) {
    const buf = Buffer.alloc(44 + sampleCount * 2);
    buf.write('RIFF',0);buf.writeUInt32LE(buf.length-8,4);buf.write('WAVEfmt ',8);
    buf.writeUInt32LE(16,16);buf.writeUInt16LE(1,20);buf.writeUInt16LE(1,22);
    buf.writeUInt32LE(24000,24);buf.writeUInt32LE(48000,28);
    buf.writeUInt16LE(2,32);buf.writeUInt16LE(16,34);buf.write('data',36);
    buf.writeUInt32LE(sampleCount*2,40);
    for(let i=0;i<sampleCount;i++)buf.writeInt16LE(Math.round(Math.sin(i/12)*4000),44+i*2);
    return buf;
}

async function readDb(page) {
    return page.evaluate(async () => {
        const db = await new Promise((ok,fail) => {
            const req = indexedDB.open('LocalBoxMusic');
            req.onsuccess = () => ok(req.result);
            req.onerror = () => fail(req.error);
        });
        const tx = db.transaction(['songs','meta','recovery'], 'readonly');
        const read = name => new Promise((ok,fail) => {
            const req = tx.objectStore(name).getAll();
            req.onsuccess = () => ok(req.result);
            req.onerror = () => fail(req.error);
        });
        const [songs, meta, recovery] = await Promise.all([read('songs'),read('meta'),read('recovery')]);
        db.close();
        const estimate = navigator.storage?.estimate ? await navigator.storage.estimate() : {};
        return {
            songs:songs.map(x=>({id:x.id,name:x.name,filename:x.filename,fileSize:x.file?.size || 0,
                fileType:x.file?.type || '',meta:x.customMeta || null})),
            metadata:meta, libraryId:localStorage.getItem('lb_library_id'),
            recovery:recovery.map(x=>({id:x.id,reason:x.reason,estimatedLogicalBytes:x.estimatedLogicalBytes,
                mediaBytes:x.mediaBytes,metadataBytes:x.metadataBytes,createdAt:x.createdAt})),
            actualBrowserStorageUsageBytes:estimate.usage ?? null,
            browserStorageQuotaBytes:estimate.quota ?? null
        };
    });
}

async function launch(browser, browserName) {
    const context = await browser.newContext({acceptDownloads:true});
    await context.route('https://accounts.google.com/**', route => route.abort());
    await context.addInitScript(() => {
        window.google = {accounts:{oauth2:{
            initTokenClient:({callback})=>({
                requestAccessToken:()=>callback({access_token:'disposable-fake-token'})
            }),
            revoke:(_token, done)=>done?.()
        }}};
    });
    const cloud = {value:null, uploaded:null, calls:[]};
    await context.route('https://www.googleapis.com/**', async route => {
        const u = new URL(route.request().url());
        cloud.calls.push({method:route.request().method(),path:u.pathname});
        let body;
        if (u.pathname.includes('/userinfo')) {
            body = {name:'Disposable Test Account',email:'disposable@example.invalid'};
        } else if (u.pathname === '/drive/v3/files' && u.searchParams.has('q')) {
            const q = u.searchParams.get('q') || '';
            body = q.includes("mimeType='application/vnd.google-apps.folder'")
                ? {files:[{id:'folder-id',name:'LocalBox'}]}
                : {files:[{id:'cloud-save-v1',name:'cloud-save.json',modifiedTime:new Date().toISOString()}]};
        } else if (u.pathname.includes('/drive/v3/files/cloud-save-v1') && u.searchParams.get('alt') === 'media') {
            body = cloud.value || {};
        } else if (u.pathname.includes('/upload/drive/v3/files')) {
            cloud.uploaded = route.request().postData();
            body = {id:'cloud-save-v1',modifiedTime:new Date().toISOString()};
        } else {
            throw new Error('Unmocked Google endpoint: ' + u.toString());
        }
        await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(body)});
    });
    const page = await context.newPage();
    page.on('dialog', d => d.accept());
    const errors = [];
    page.on('pageerror',error => errors.push(error.message));
    async function app() {
        await page.goto(origin+'/main.html',{waitUntil:'domcontentloaded'});
        await page.waitForFunction(() => localStorage.getItem('lb_library_id') &&
            document.querySelector('#trackList'),null,{timeout:25000});
    }
    return {context,page,app,cloud,errors};
}

async function testBrowser(browserType,name) {
    const browser = await browserType.launch({headless:true});
    const result={browser:name,version:browser.version(),passed:[],failed:[],metrics:{},consoleWarnings:[]};
    let currentPage = null;
    const run = async (testName,fn) => {
        try {await fn();result.passed.push(testName);}
        catch (error) {
            let diagnostics=null;
            try {diagnostics = await currentPage?.evaluate(async() => {
                const db=await new Promise((resolve,reject)=>{
                    const req=indexedDB.open('LocalBoxMusic');
                    req.onsuccess=()=>resolve(req.result);req.onerror=()=>reject(req.error);
                });
                const tx=db.transaction(['songs','recovery'],'readonly');
                const count=await new Promise(resolve=>{
                    const req=tx.objectStore('songs').count();req.onsuccess=()=>resolve(req.result);
                });
                const recovery=await new Promise(resolve=>{
                    const req=tx.objectStore('recovery').getAll();req.onsuccess=()=>resolve(req.result.map(x=>({id:x.id,reason:x.reason,createdAt:x.createdAt,songCount:x.songs?.length})));
                });
                db.close();
                return {count,recovery,toasts:[...document.querySelectorAll('.toast')].map(el=>el.textContent),
                    libraryId:localStorage.getItem('lb_library_id')};
            });} catch(_){}
            result.failed.push({test:testName,error:String(error.stack||error),diagnostics});
        }
    };
    try {
        const t = await launch(browser,name);
        currentPage=t.page;
        t.page.on('console',msg=>{if(msg.type()==='error'||msg.type()==='warning')result.consoleWarnings.push(msg.text().slice(0,300));});
        try {
            await run('Fresh library / stable ID / audio import',async()=>{
                await t.app();
                const initial = await readDb(t.page);
                assert.ok(initial.libraryId?.startsWith('lb-'));
                await t.page.locator('#fileUpload').setInputFiles({
                    name:'sample.wav',mimeType:'audio/wav',buffer:waveBuffer()
                });
                await t.page.waitForFunction(()=>document.querySelectorAll('#trackList .track-row').length === 1);
                const added = await readDb(t.page);
                assert.equal(added.songs.length,1);
                assert.equal(added.songs[0].fileSize,waveBuffer().length);
                await t.page.reload();
                const reloaded = await readDb(t.page);
                assert.equal(reloaded.songs.length,1);
                assert.equal(reloaded.libraryId,initial.libraryId);
                result.metrics.beforeCheckpointBytes=reloaded.actualBrowserStorageUsageBytes;
                result.metrics.libraryFileBytes=reloaded.songs[0].fileSize;
            });
            let backupPath;
            await run('Cloud v1 metadata restore with local File preserved',async()=>{
                const local=await readDb(t.page);
                t.cloud.value={format:'localbox-cloud-save',version:1,
                    songs:[{id:local.songs[0].id,name:'Cloud edited',
                        filename:'DO-NOT-REPLACE.mp3',file:null,
                        customMeta:{title:'Edited from cloud',artist:'Cloud test'}}],
                    playlists:{'Cloud list':[local.songs[0].id]},
                    favorites:[local.songs[0].id],queue:[local.songs[0].id],settings:{}};
                await t.page.evaluate(()=>window.googleSignIn());
                await t.page.waitForFunction(()=>document.getElementById('googleSignedIn')?.classList.contains('hidden')===false,null,{timeout:20000});
                await t.page.evaluate(()=>window.restoreFromGoogleDrive());
                await t.page.waitForFunction(()=>localStorage.getItem('lb_playlists')?.includes('Cloud list'),null,{timeout:20000});
                const restored = await readDb(t.page);
                assert.equal(restored.songs[0].meta?.title,'Edited from cloud');
                assert.equal(restored.songs[0].filename,'sample.wav');
                assert.equal(restored.songs[0].fileSize,waveBuffer().length);
                assert.ok(restored.recovery.some(x=>x.reason==='google-drive-restore'));
                assert.ok(!restored.recovery.some(x=>x.id==='__localbox_pending_restore__'));
                result.metrics.cloudCheckpointLogicalBytes=restored.recovery.find(x=>x.reason==='google-drive-restore')?.estimatedLogicalBytes;
                result.metrics.afterCloudCheckpointBytes=restored.actualBrowserStorageUsageBytes;
                await t.page.reload();
                const persisted=await readDb(t.page);
                assert.equal(persisted.songs[0].meta?.title,'Edited from cloud');
                assert.equal(persisted.songs[0].fileSize,waveBuffer().length);
            });
            await run('Google cloud save remains metadata-only',async()=>{
                await t.page.evaluate(()=>window.googleSignIn());
                await t.page.waitForFunction(()=>document.getElementById('googleSignedIn')?.classList.contains('hidden')===false);
                await t.page.evaluate(()=>window.saveToGoogleDrive());
                await t.page.waitForFunction(()=>document.getElementById('googleSyncStatus')?.textContent.includes('Saved to Google Drive'));
                assert.ok(t.cloud.uploaded);
                assert.ok(!t.cloud.uploaded.includes('data:audio'));
                assert.ok(!t.cloud.uploaded.includes('RIFF'));
                assert.ok(!t.cloud.uploaded.includes('DO-NOT-REPLACE.mp3'));
                assert.ok(t.cloud.uploaded.includes('localbox-cloud-save'));
            });
            await run('ZIP backup/restore and recovery undo',async()=>{
                const [download] = await Promise.all([
                    t.page.waitForEvent('download',{timeout:20000}),
                    t.page.evaluate(()=>window.exportData())
                ]);
                backupPath=await download.path();
                await t.page.locator('#fileUpload').setInputFiles({
                    name:'second.wav',mimeType:'audio/wav',buffer:waveBuffer(10000)
                });
                await t.page.waitForFunction(()=>document.querySelectorAll('#trackList .track-row').length===2,null,{timeout:20000});
                const before=await readDb(t.page);
                await t.page.locator('#backupImport').setInputFiles(backupPath);
                // Observe completion at the app layer, not a transient DB count.
                await t.page.waitForFunction(()=>
                    [...document.querySelectorAll('.toast')].some(el=>
                        el.textContent.includes('Restored 1 tracks from ZIP') ||
                        el.textContent.includes('Could not restore ZIP backup')
                    ),null,{timeout:30000});
                const restored=await readDb(t.page);
                assert.equal(restored.songs.length,1,'ZIP restore may not roll back silently');
                assert.ok(restored.recovery.some(x=>x.reason==='zip-restore'));
                assert.ok(restored.recovery.length<=3);
                result.metrics.afterZipCheckpointBytes=restored.actualBrowserStorageUsageBytes;
                await t.page.evaluate(()=>window.nav('settings'));
                await Promise.all([
                    t.page.waitForNavigation({waitUntil:'domcontentloaded',timeout:20000}),
                    t.page.getByText('Restore previous recovery checkpoint').click()
                ]);
                await t.page.waitForFunction(async()=>{
                    const req=indexedDB.open('LocalBoxMusic');
                    const db=await new Promise(resolve=>{req.onsuccess=()=>resolve(req.result)});
                    const txn=db.transaction('songs','readonly'),g=txn.objectStore('songs').count();
                    const count=await new Promise(resolve=>{g.onsuccess=()=>resolve(g.result)});
                    db.close();return count===2;
                },null,{timeout:20000});
                const undone=await readDb(t.page);
                assert.equal(undone.songs.length,2);
                assert.equal(undone.libraryId,before.libraryId);
                result.metrics.afterRecoveryUndoBytes=undone.actualBrowserStorageUsageBytes;
                result.metrics.checkpoints=undone.recovery;
            });
            await run('No fatal browser errors',async()=>{
                // Network requests for Google Identity are intentionally intercepted.
                assert.deepEqual(t.errors,[]);
            });
        } finally {await t.context.close();}
        const m=await launch(browser,name);
        currentPage=m.page;
        m.page.on('console',msg=>{if(msg.type()==='error'||msg.type()==='warning')result.consoleWarnings.push(msg.text().slice(0,300));});
        try {
            await run('Legacy database migration, conflict preservation, repeated launch',async()=>{
                await m.page.goto(origin+'/seed');
                await m.page.evaluate(async()=>{
                    async function seed(name,songs){
                        const req=indexedDB.open(name,name==='LocalBoxMusic'?2:1);
                        const db=await new Promise((resolve,reject)=>{
                            req.onupgradeneeded=()=>{
                                const d=req.result;
                                if(!d.objectStoreNames.contains('songs'))d.createObjectStore('songs',{keyPath:'id'});
                                if(name==='LocalBoxMusic'){
                                    if(!d.objectStoreNames.contains('meta'))d.createObjectStore('meta',{keyPath:'id'});
                                    if(!d.objectStoreNames.contains('recovery'))d.createObjectStore('recovery',{keyPath:'id'});
                                }
                            };
                            req.onsuccess=()=>resolve(req.result);
                            req.onerror=()=>reject(req.error);
                        });
                        await new Promise((resolve,reject)=>{
                            const tx=db.transaction('songs','readwrite');
                            songs.forEach(song=>tx.objectStore('songs').put(song));
                            tx.oncomplete=resolve;tx.onerror=()=>reject(tx.error);
                        });
                        db.close();
                    }
                    await seed('LocalBoxMusic',[{id:'conflict',name:'Newer song',file:new Blob([1,2,3])}]);
                    await seed('GreenBoxMusic',[
                        {id:'conflict',name:'Older conflict',file:new Blob([8,9])},
                        {id:'legacy-song',name:'Old-only track',file:new Blob([new Uint8Array([7,8,9,10])])}
                    ]);
                });
                await m.app();
                await m.page.waitForFunction(()=>document.querySelectorAll('#trackList .track-row').length===2,null,{timeout:20000});
                let data=await readDb(m.page);
                assert.equal(data.songs.find(x=>x.id==='conflict').name,'Newer song');
                assert.equal(data.songs.find(x=>x.id==='legacy-song').fileSize,4);
                await m.page.reload();
                data=await readDb(m.page);
                assert.equal(data.songs.length,2);
                assert.equal(data.songs.find(x=>x.id==='conflict').name,'Newer song');
                const exists=await m.page.evaluate(async()=>{
                    const req=indexedDB.open('GreenBoxMusic');
                    const db=await new Promise(resolve=>{req.onsuccess=()=>resolve(req.result)});
                    const t=db.transaction('songs','readonly'),n=t.objectStore('songs').count();
                    const count=await new Promise(resolve=>{n.onsuccess=()=>resolve(n.result)});
                    db.close();return count;
                });
                assert.equal(exists,2);
            });
        } finally {await m.context.close();}
        const interrupted = await launch(browser,name);
        currentPage=interrupted.page;
        try {
            await run('Interrupted LocalStorage restore retries safely on next launch',async()=>{
                await interrupted.app();
                await interrupted.page.locator('#fileUpload').setInputFiles({
                    name:'protected.wav',mimeType:'audio/wav',buffer:waveBuffer(4000)
                });
                await interrupted.page.waitForFunction(()=>document.querySelectorAll('#trackList .track-row').length===1);
                const initial=await readDb(interrupted.page);
                interrupted.cloud.value={format:'localbox-cloud-save',version:1,
                    songs:[{id:initial.songs[0].id,name:'Would be cloud edit',
                        customMeta:{title:'Should be rolled back'}}],
                    playlists:{Failed:['not-in-library']},settings:{}};
                await interrupted.page.evaluate(()=>window.googleSignIn());
                await interrupted.page.waitForFunction(()=>document.getElementById('googleSignedIn')?.classList.contains('hidden')===false);
                await interrupted.page.evaluate(()=>{
                    const originalSet=Storage.prototype.setItem;
                    const originalRemove=Storage.prototype.removeItem;
                    Storage.prototype.setItem=function(key,value){
                        if(key==='lb_settings')throw new Error('Simulated local storage failure');
                        return originalSet.call(this,key,value);
                    };
                    Storage.prototype.removeItem=function(key){
                        if(key==='lb_settings')throw new Error('Simulated persistent local storage failure');
                        return originalRemove.call(this,key);
                    };
                });
                await interrupted.page.evaluate(()=>window.restoreFromGoogleDrive());
                await interrupted.page.waitForFunction(()=>
                    [...document.querySelectorAll('.toast')].some(el=>el.textContent.includes('Cloud restore failed')),null,{timeout:20000});
                const broken=await readDb(interrupted.page);
                assert.ok(broken.recovery.some(x=>x.id==='__localbox_pending_restore__'),
                    'Failed rollback should retain a restart marker');
                await interrupted.page.reload();
                await interrupted.page.waitForFunction(()=>
                    [...document.querySelectorAll('.toast')].some(el=>el.textContent.includes('Interrupted restore recovered')),null,{timeout:20000});
                const recovered=await readDb(interrupted.page);
                assert.ok(!recovered.recovery.some(x=>x.id==='__localbox_pending_restore__'));
                assert.equal(recovered.songs.length,1);
                assert.equal(recovered.songs[0].fileSize,waveBuffer(4000).length);
                assert.notEqual(recovered.songs[0].meta?.title,'Should be rolled back');
            });
        } finally {await interrupted.context.close();}
    } catch(error) {
        result.failed.push({test:'Browser setup',error:String(error.stack||error)});
    } finally {await browser.close();}
    results.push(result);
    console.log(JSON.stringify(result,null,2));
}

try {
    for (const [name,type] of [['Chromium',chromium],['Firefox',firefox]]) {
        try { await testBrowser(type,name); }
        catch(error) {results.push({browser:name,passed:[],failed:[{test:'Browser launch',error:String(error)}]});}
    }
} finally {
    await new Promise(resolve=>server.close(resolve));
}
console.log('LOCALBOX_BROWSER_ACCEPTANCE_RESULTS=' + JSON.stringify(results));
if(results.some(r=>r.failed?.length))process.exitCode=1;
