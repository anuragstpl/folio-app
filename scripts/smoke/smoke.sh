#!/usr/bin/env bash
# Smoke test on an emulator: banner and insets, import an EPUB through the file input,
# open it, turn a page, and read aloud (needs a text-to-speech engine on the image).
set -u
APK="$1"; OUT="${2:-smoke-out}"
PKG=com.anuragstpl.folio
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT"
shot() { adb exec-out screencap -p > "$OUT/$1.png"; }
js() { python3 "$HERE/cdp.py" "$1" | tee -a "$OUT/js.log"; }
calm() {
  for _ in 1 2 3; do
    adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; adb pull /sdcard/ui.xml "$OUT/ui.xml" >/dev/null 2>&1
    if grep -q "isn't responding" "$OUT/ui.xml" 2>/dev/null; then
      xy=$(python3 -c "
import re,xml.etree.ElementTree as E
for n in E.parse('$OUT/ui.xml').getroot().iter('node'):
  if n.get('text')=='Wait':
    a=list(map(int,re.findall(r'\d+',n.get('bounds'))));print((a[0]+a[2])//2,(a[1]+a[3])//2);break")
      [ -n "$xy" ] && adb shell input tap $xy; sleep 2
    else return 0; fi
  done
}
python3 "$HERE/make_epub.py" "$OUT/test.epub"
B64=$(base64 -w0 "$OUT/test.epub")
adb shell settings put global hide_error_dialogs 1   # no "isn't responding" dialogs over the test
adb shell settings put system screen_off_timeout 600000
adb shell svc power stayon true
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard || true
adb install -r -g "$APK"
sleep 45; calm
adb shell input keyevent KEYCODE_HOME; sleep 2; calm
adb shell am start -W -n "$PKG/.MainActivity"
sleep 15; calm; shot 01-library-empty
PID=$(adb shell pidof "$PKG" | tr -d '\r')
SOCK=$(adb shell cat /proc/net/unix | grep -o "webview_devtools_remote_$PID" | head -1)
echo "pid=$PID sock=$SOCK"
adb forward tcp:9222 "localabstract:$SOCK"; sleep 2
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
adb logcat -d | grep -iE "folio|mobilekit|Tauri|AndroidRuntime|TextToSpeech" | tail -300 > "$OUT/logcat.txt" 2>/dev/null || true
ls -la "$OUT"
