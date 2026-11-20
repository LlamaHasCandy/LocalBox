import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';
import { deflateRawSync } from 'node:zlib';

const html = readFileSync(new URL('../main.html', import.meta.url), 'utf8');

function section(begin, end) {
    const start = html.indexOf(begin);
    const finish = html.indexOf(end, start + begin.length);
    assert.ok(start >= 0 && finish > start, 'Missing testable section: ' + begin);
    return html.slice(start + begin.length, finish);
}

function request(result) {
    const req = { result, onsuccess: null, onerror: null };
    queueMicrotask(() => req.onsuccess?.());
    return req;
}

function testHelpers() {
    const store = new Map();
    const localStorage = {
        getItem: key => store.has(key) ? store.get(key) : null,
        setItem: (key, value) => { store.set(key, String(value)); },
        removeItem: key => store.delete(key)
    };
    const scope = vm.createContext({
        window: {},
        console,
        localStorage,
        LIBRARY_ID_KEY: 'lb_library_id',
        LOCAL_DATA_KEYS: ['lb_library_id'],
        libraryId: null,
        crypto: { randomUUID: () => '00000000-1111-4222-8333-123456789abc' },
        createID: () => 'fallback-12345678',
        db: null
    });
    const functions = vm.runInContext(
        section('// --- DATA PROTECTION HELPERS START ---', '// --- DATA PROTECTION HELPERS END ---') +
        '\n({ isValidLibraryId, currentLibraryId, mergeCloudSongMetadata, safeRestoredPlaylists });',
        scope
    );
    return { functions, store };
}

function zipHelpers(songs) {
    const context = vm.createContext({
        Blob,
        DataView,
        Uint8Array,
        TextEncoder,
        TextDecoder,
        DecompressionStream,
        Response,
        Date,
        Math,
        STATE: {
            songs, playlists: {}, youtubePlaylists: new Set(),
            history: [], favorites: new Set(), queue: [], settings: {}
        },
        currentLibraryId: () => 'lb-00000000-1111-4222-8333-123456789abc',
        showToast: () => {}
    });
    return vm.runInContext(
        section('// --- Library ZIP backup helpers ---', 'window.exportData = async function() {') +
        '\n({ createLibraryZip, findZipEntries, readZipEntry, zipCrc32, zipLocalHeader, zipCentralHeader, zipEndRecord, zipDosDateTime });',
        context
    );
}

test('app inline JavaScript compiles', () => {
    const body = html.match(/<script>([\s\S]*?)<\/script>/)?.[1];
    assert.ok(body, 'Missing application script');
    assert.doesNotThrow(() => new vm.Script(body));
});

test('library identity persists and is reused between reads', () => {
    const { functions, store } = testHelpers();
    const first = functions.currentLibraryId();
    assert.ok(functions.isValidLibraryId(first));
    assert.equal(first, functions.currentLibraryId());
    assert.equal(store.get('lb_library_id'), first);
    assert.equal(functions.isValidLibraryId('__proto__'), false); // Reject potentially unsafe object keys.
    assert.equal(functions.isValidLibraryId(''), false);
});

test('cloud metadata restore never replaces local media or file details', () => {
    const { functions } = testHelpers();
    const audio = new Blob([Uint8Array.of(1, 2, 3)], { type: 'audio/mpeg' });
    const local = { id:'track-1', name:'Local title', file:audio, filename:'local.mp3',
        size:3, type:'audio/mpeg', customMeta:{id:'track-1',title:'Old',artist:'Old artist'} };
    const remote = { id:'track-1', name:'Cloud title', file:null, filename:'remote.mp3',
        type:'audio/other', size:0, customMeta:{id:'other-id', title:'New',artist:'Cloud artist',album:'Album'} };
    const result = functions.mergeCloudSongMetadata(local, remote);
    assert.strictEqual(result.file, audio);
    assert.equal(result.filename, local.filename);
    assert.equal(result.size, local.size);
    assert.equal(result.type, local.type);
    assert.equal(result.customMeta.id, local.id);
    assert.equal(result.customMeta.title, 'New');
    assert.equal(result.customMeta.artist, 'Cloud artist');
    assert.equal(local.customMeta.title, 'Old');
});

test('restored playlist names and track IDs are sanitized', () => {
    const { functions } = testHelpers();
    const raw = JSON.parse('{"good":["id1","missing"],"__proto__":["id1"],"constructor":["id1"]}');
    const sanitized = functions.safeRestoredPlaylists(raw, new Set(['id1']));
    assert.deepEqual(JSON.parse(JSON.stringify(sanitized)), {good:['id1']});
    assert.equal(Object.prototype.hasOwnProperty.call(sanitized, '__proto__'), false);
});

function createLegacyMigrationHarness(initial, legacySongs) {
    const local = new Map(initial.map(song => [song.id, song]));
    let legacyClosed = 0, deleted = false, failNext = false;
    const oldDb = {
        objectStoreNames:{contains: key => key === 'songs'},
        transaction: () => ({objectStore: () => ({getAll: () => request(legacySongs)})}),
        close: () => { legacyClosed++; }
    };
    const db = {
        transaction: () => {
            const tx = {oncomplete:null,onerror:null,onabort:null,error:null};
            let pending = 0, aborted = false;
            const store = {
                get: id => {
                    pending++;
                    const r = {result:undefined,onsuccess:null};
                    queueMicrotask(() => {
                        if (aborted) return;
                        if (failNext) {
                            failNext = false; aborted = true;
                            tx.error = new Error('Simulated interruption');
                            tx.onabort?.();
                            return;
                        }
                        r.result = local.get(id);
                        r.onsuccess?.();
                        pending--;
                        if (pending === 0) queueMicrotask(() => tx.oncomplete?.());
                    });
                    return r;
                },
                put: song => {local.set(song.id,song);}
            };
            tx.objectStore = () => store;
            return tx;
        }
    };
    const warnings = [];
    const scope = vm.createContext({
        indexedDB:{open: () => request(oldDb),deleteDatabase:() => {deleted=true;}},
        db,console,showToast:(message,isError)=>{if(isError)warnings.push(message);},
        dbTx:async (_name, _mode, callback) => callback({
            getAll:() => ({result:[...local.values()]})
        }).result
    });
    const migration = vm.runInContext(
        'async function migrateLegacy() {' +
        section('async function migrateLegacy() {', 'function cleanSpotdownTitle(') +
        '\nmigrateLegacy;', scope);
    return {local, warnings, migration,
        interrupt:()=>{failNext=true;}, stats:()=>({deleted,legacyClosed})};
}

test('legacy migration skips colliding and duplicate IDs and preserves existing files', async () => {
    const h = createLegacyMigrationHarness(
        [{id:'same',name:'Keep newer file',file:{size:7}}],
        [{id:'same',name:'Old conflicting file',file:{size:9}},
         {id:'legacy',name:'Old saved file',file:{size:12}},
         {id:'legacy',name:'Duplicate legacy file',file:{size:99}}]
    );
    await h.migration();
    assert.equal(h.local.get('same').name,'Keep newer file');
    assert.equal(h.local.get('legacy').file.size,12);
    assert.equal(h.stats().deleted,false);
    assert.equal(h.stats().legacyClosed,1);
    assert.ok(h.warnings.some(x=>x.includes('conflicts')));
});

test('legacy migration retries interrupted transaction and repeated launches remain idempotent', async () => {
    const h = createLegacyMigrationHarness([],[{id:'legacy',name:'Saved old song',file:{size:12}}]);
    h.interrupt();
    await h.migration();
    assert.equal(h.local.has('legacy'),false);
    assert.equal(h.stats().deleted,false);
    await h.migration();
    assert.equal(h.local.get('legacy').file.size,12);
    await h.migration();
    assert.equal(h.local.size,1);
    assert.equal(h.stats().legacyClosed,3);
});

test('ZIP backup retains media, library identity, and readable JSON', async () => {
    const data = Uint8Array.of(4, 8, 15, 16, 23, 42);
    const audio = new Blob([data], {type:'audio/mpeg'});
    const z = zipHelpers([{ id:'track-1',name:'Song', filename:'song.mp3',file:audio }]);
    const archive = await z.createLibraryZip();
    const entries = await z.findZipEntries(archive);
    const manifest = JSON.parse(await z.readZipEntry(archive, entries.get('manifest.json'), true));
    assert.equal(manifest.version, 2);
    assert.equal(manifest.libraryId, 'lb-00000000-1111-4222-8333-123456789abc');
    assert.equal(manifest.media.length, 1);
    const restored = await z.readZipEntry(archive, entries.get(manifest.media[0].path));
    assert.deepEqual([...new Uint8Array(await restored.arrayBuffer())], [...data]);
});

test('deflate ZIP entries use compressed length and verify CRC', async () => {
    const z = zipHelpers([]);
    const text = 'hello LocalBox '.repeat(24);
    const raw = new TextEncoder().encode(text);
    const compressed = deflateRawSync(raw);
    assert.ok(compressed.length < raw.length);
    const name = new TextEncoder().encode('test.txt');
    const dt = z.zipDosDateTime();
    const crc = z.zipCrc32(raw);
    const local = z.zipLocalHeader(name, crc, raw.length, dt);
    const central = z.zipCentralHeader(name, crc, raw.length, 0, dt);
    const l = new DataView(local.buffer), c = new DataView(central.buffer);
    l.setUint16(8, 8, true);
    l.setUint32(18, compressed.length, true);
    l.setUint32(22, raw.length, true);
    c.setUint16(10, 8, true);
    c.setUint32(20, compressed.length, true);
    c.setUint32(24, raw.length, true);
    const end = z.zipEndRecord(1, central.length, local.length + compressed.length);
    const archive = new Blob([local, compressed, central, end]);
    const entry = (await z.findZipEntries(archive)).get('test.txt');
    assert.equal(entry.compressedSize, compressed.length);
    assert.equal(entry.size, raw.length);
    assert.equal(await z.readZipEntry(archive, entry, true), text);
    const invalid = { ...entry, crc: 0 };
    await assert.rejects(() => z.readZipEntry(archive, invalid), /CRC verification/);
});

test('restore transaction includes checkpoint and both library stores', () => {
    const helper = section('// --- DATA PROTECTION HELPERS START ---', '// --- DATA PROTECTION HELPERS END ---');
    assert.match(helper, /db\.transaction\(\['songs', 'meta', 'recovery'\], 'readwrite'\)/);
    assert.match(helper, /checkpointStore\.put\(/);
    assert.match(helper, /tx\.oncomplete/);
    assert.match(html, /commitSongsWithRecovery\(updatedSongs, 'google-drive-restore', false\)/);
    assert.match(html, /commitSongsWithRecovery\(songs, 'zip-restore', true\)/);
});


test('Google v1 restoration persists cloud metadata while retaining local audio', async () => {
    const {functions} = testHelpers();
    const file = new Blob([Uint8Array.of(99, 42)], {type:'audio/mpeg'});
    const existing = {id:'track-1',name:'Original',file,filename:'original.mp3',type:'audio/mpeg',size:2};
    const state = {songs:[existing],playlists:{},youtubePlaylists:new Set(),
        history:[],favorites:new Set(),queue:[],settings:{labs:{},eq:{}},currentView:'home'};
    const cloud = {
        format:'localbox-cloud-save',version:1,songs:[{
            id:'track-1',name:'Edited on other device',file:null,filename:'bad.mp3',
            customMeta:{title:'Cloud title', artist:'Cloud artist'}
        }],
        playlists:{'Saved':['track-1']}, favorites:['track-1'], queue:['track-1']
    };
    let committed = null, persisted = null, rollbackCalled = false;
    const scope = vm.createContext({
        googleUser:{email:'test@example.com'}, googleDriveFileId:'test-file',
        findOrCreateGoogleDriveSave:async()=>{}, driveRequest:async()=>({json:async()=>cloud}),
        currentLibraryId:()=> 'lb-00000000-1111-4222-8333-123456789abc',
        isValidLibraryId:functions.isValidLibraryId,
        mergeCloudSongMetadata:functions.mergeCloudSongMetadata,
        safeRestoredPlaylists:functions.safeRestoredPlaylists,
        STATE:state, confirm:()=>true, console, Set, Map, Date,
        commitSongsWithRecovery:async(songs,reason,replace)=>{
            committed={songs,reason,replace}; return 'checkpoint-1';
        },
        persistCoreStateStrict:(next,id)=>{persisted={next,id};},
        finishRecoveryCheckpoint:async()=>{},
        applyCoreState:next=>{Object.assign(state,next);},
        rollbackRecoveryCheckpoint:async()=>{rollbackCalled=true;},
        loadCoreData:async()=>{},
        applySettingsStyle:()=>{},window:{nav:()=>{}},
        renderRightQueue:()=>{},setGoogleSyncStatus:()=>{},showToast:()=>{}
    });
    const restore = vm.runInContext(
        'async function restoreFromGoogleDrive() {' +
        section('async function restoreFromGoogleDrive() {',
                'window.restoreFromGoogleDrive = restoreFromGoogleDrive;') +
        '\nrestoreFromGoogleDrive;',scope
    );
    await restore();
    assert.ok(committed);
    assert.equal(committed.reason, 'google-drive-restore');
    assert.equal(committed.replace, false);
    assert.strictEqual(committed.songs[0].file, file);
    assert.equal(committed.songs[0].filename, 'original.mp3');
    assert.equal(committed.songs[0].customMeta.title, 'Cloud title');
    assert.equal(persisted.next.playlists.Saved[0], 'track-1');
    assert.strictEqual(state.songs[0].file, file);
    assert.equal(rollbackCalled, false);
});

test('Google restoration rejects a different non-empty library identity', async () => {
    const {functions} = testHelpers();
    let wrote = false, errors = [];
    const cloud = {format:'localbox-cloud-save', version:1,libraryId:'lb-remote-12345678',
        songs:[{id:'track-1',name:'Remote'}],playlists:{}};
    const scope = vm.createContext({
        googleUser:{},googleDriveFileId:'file',
        findOrCreateGoogleDriveSave:async()=>{},
        driveRequest:async()=>({json:async()=>cloud}),
        currentLibraryId:()=> 'lb-local-12345678',
        isValidLibraryId:functions.isValidLibraryId,
        STATE:{songs:[{id:'track-1'}]},
        commitSongsWithRecovery:async()=>{wrote=true;},
        console:{error:()=>{}},
        showToast:(message,isError)=>{if(isError)errors.push(message);}
    });
    const restore = vm.runInContext(
        'async function restoreFromGoogleDrive() {' +
        section('async function restoreFromGoogleDrive() {',
                'window.restoreFromGoogleDrive = restoreFromGoogleDrive;') +
        '\nrestoreFromGoogleDrive;',scope
    );
    await restore();
    assert.equal(wrote,false);
    assert.ok(errors.some(message=>message.includes('another library')));
});

test('Google v1 save format and existing Google sign-in remain available', () => {
    assert.match(html, /format:'localbox-cloud-save', version:1/);
    assert.match(html, /google\.accounts\.oauth2\.initTokenClient/);
    assert.match(html, /window\.saveToGoogleDrive = saveToGoogleDrive/);
    assert.match(html, /window\.restoreFromGoogleDrive = restoreFromGoogleDrive/);
    assert.match(html, /version !== 1/);
});

test('partial LocalStorage failure is reported and rollback retries other keys', () => {
    const keys = ['lb_playlists','lb_settings','lb_library_id'];
    const values = new Map([['lb_playlists','old-playlist'],['lb_settings','old-settings'],['lb_library_id','lb-library123']]);
    let failSettings = 2;
    const storage = {
        getItem:key => values.get(key) ?? null,
        setItem:(key,value) => {
            if (key==='lb_settings' && failSettings-- > 0) throw new Error('StorageQuotaExceeded');
            values.set(key,String(value));
        },
        removeItem:key => values.delete(key)
    };
    const scope = vm.createContext({
        window:{},console,localStorage:storage,
        LOCAL_DATA_KEYS:keys, LIBRARY_ID_KEY:'lb_library_id', libraryId:null,
        RECOVERY_PENDING_ID:'__localbox_pending_restore__',RECOVERY_MAX_CHECKPOINTS:3
    });
    const fns = vm.runInContext(
        section('// --- DATA PROTECTION HELPERS START ---','// --- DATA PROTECTION HELPERS END ---') +
        '\n({persistCoreStateStrict,restoreLocalKeys});',
        scope
    );
    const next = {
        playlists:{New:['track']},history:[],queue:[],favorites:new Set(),
        youtubePlaylists:new Set(),settings:{eq:{}}
    };
    assert.throws(()=>fns.persistCoreStateStrict(next,'lb-different456'),
        /rollback also failed/);
    // No silent success: the original playlist and library ID are recovered.
    assert.equal(values.get('lb_playlists'),'old-playlist');
    assert.equal(values.get('lb_library_id'),'lb-library123');
    // When storage becomes writable again, the checkpoint can restore all keys.
    fns.restoreLocalKeys(Object.fromEntries(keys.map(k=>[k, {
        lb_playlists:'old-playlist',lb_settings:'old-settings',lb_library_id:'lb-library123'
    }[k]])));
    assert.equal(values.get('lb_settings'),'old-settings');
});

test('startup includes recovery replay and limits checkpoints to three', () => {
    const helper=section('// --- DATA PROTECTION HELPERS START ---','// --- DATA PROTECTION HELPERS END ---');
    assert.match(html,/await recoverPendingRestore\(\); await migrateLegacy\(\)/);
    assert.match(helper,/checkpointStore\.put\(\{ id:RECOVERY_PENDING_ID/);
    assert.match(helper,/\.slice\(RECOVERY_MAX_CHECKPOINTS - 1\)/);
    assert.match(helper,/rollbackRecoveryCheckpoint\(marker\.checkpointId\)/);
    assert.match(helper,/await finishRecoveryCheckpoint\(marker\.checkpointId\)/);
});
