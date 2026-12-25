#!/usr/bin/env bash
# iOS walkthrough on the iPhone simulator, made from smoke.sh (Smoke test on an emulator: banner and insets, import an EPUB through the file input,)
# Run by .github/workflows/ios-sim.yml: SMOKE_HEAD=ios-head.sh scripts/smoke/ios-smoke.sh <App.app> <out>
PKG=com.anuragstpl.folio
source "$(dirname "$0")/ios-head.sh"
HERE="$(cd "$(dirname "$0")" && pwd)"
python3 "$HERE/make_epub.py" "$OUT/test.epub"
B64=$(base64 < "$OUT/test.epub" | tr -d '\n')
shot 01-library-empty
connect
js "JSON.stringify({banner: getComputedStyle(document.documentElement).getPropertyValue('--banner'), top: getComputedStyle(document.documentElement).getPropertyValue('--top'), bottom: getComputedStyle(document.documentElement).getPropertyValue('--bottom')})"
js "(async()=>{const b=Uint8Array.from(atob('$B64'),c=>c.charCodeAt(0)); const f=new File([b],'The Lamp at Gull Point.epub',{type:'application/epub+zip'}); const dt=new DataTransfer(); dt.items.add(f); const i=document.getElementById('file-input'); i.files=dt.files; i.dispatchEvent(new Event('change',{bubbles:true})); await new Promise(r=>setTimeout(r,6000)); return document.getElementById('grid').innerText.slice(0,200)})()"
sleep 2; shot 02-library-book
js "(async()=>{const c=document.querySelector('#grid .cover')||document.querySelector('#grid button'); c.click(); await new Promise(r=>setTimeout(r,4000)); return JSON.stringify({reader: !document.getElementById('screen-reader').hidden, title: document.getElementById('reader-book-title').innerText, foot: document.getElementById('foot-left').innerText+' | '+document.getElementById('foot-right').innerText})})()"
shot 03-reader
adb shell input swipe 900 1200 200 1200 200; sleep 2
js "document.getElementById('foot-right').innerText"
shot 04-page-turned
js "(async()=>{document.getElementById('page').dispatchEvent(new MouseEvent('click',{bubbles:true,clientX:innerWidth/2,clientY:innerHeight/2})); await new Promise(r=>setTimeout(r,1500)); return 'panel hidden='+document.getElementById('panel').hidden})()"
shot 05-panel
js "(async()=>{window.__seen=[]; const t=setInterval(()=>{const s=document.querySelector('.speaking'); window.__seen.push(s?s.innerText.slice(0,40):'-')},1000); document.getElementById('btn-listen').click(); await new Promise(r=>setTimeout(r,25000)); clearInterval(t); return JSON.stringify({listen: document.getElementById('listen-text').innerText, distinct: [...new Set(window.__seen)]})})()"
shot 06-reading-aloud
adb shell dumpsys package queries 2>/dev/null | grep -i "tts" | head -5 > "$OUT/tts.txt" || true
adb shell cmd package query-services -a android.intent.action.TTS_SERVICE >> "$OUT/tts.txt" 2>&1 || true
finish
