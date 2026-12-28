// Exercise a disposable local renderer through the WebView2 test endpoint.
import assert from 'node:assert/strict'
import {spawn, execFileSync} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync, readFileSync} from 'node:fs'
import {createServer} from 'node:http'
import {resolve, join} from 'node:path'
import {setTimeout as wait} from 'node:timers/promises'

const folder = mkdtempSync(resolve('.local','recovery-'))
const visits = []
const server = createServer((req,res) => {
  res.setHeader('Cache-Control','no-store')
  if (req.url === '/ready') {
    visits.push(req.headers.cookie || '')
    return res.end('ok')
  }
  res.setHeader('Content-Type','text/html')
  if (req.url === '/' && !visits.length) res.setHeader('Set-Cookie','profile=original; Path=/; HttpOnly')
  res.end(`<title>Recovery check</title><script>
    if (window.chrome?.webview) {
      fetch('/ready')
    }
  </script>`)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const url = 'http://127.0.0.1:'+server.address().port+'/'
const child = spawn(resolve(process.argv[2]), [url], {
  env: {...process.env, LOCALAPPDATA:folder,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port=0 --remote-debugging-address=127.0.0.1'},
  stdio:'ignore'
})
async function until(check, failure) {
  for (let i=0; i<100; i++) {
    assert.equal(child.exitCode,null,'Native exited unexpectedly')
    if (check()) return
    await wait(250)
  }
  throw Error(failure)
}
try {
  await until(()=>visits.length,'No initial WebView2 navigation')
  const port = Number(readFileSync(join(folder,'Carbon Native','WebView2','EBWebView','DevToolsActivePort'),'utf8').split('\n')[0])
  const host = '127.0.0.1:'+port
  async function stopRenderer() {
    const targets = await (await fetch('http://'+host+'/json/list')).json()
    const page = targets.find(p=>p.url===url && p.type==='page')
    assert.ok(page?.webSocketDebuggerUrl.startsWith('ws://'+host+'/'))
    const socket = new WebSocket(page.webSocketDebuggerUrl)
    await once(socket,'open',{signal:AbortSignal.timeout(8000)})
    try {
      socket.send(JSON.stringify({id:1,method:'Page.crash'}))
      await wait(1000)
    } finally { socket.close() }
  }
  await stopRenderer()
  await until(()=>visits.length>1,'No WebView2 recovery after renderer exit')
  await wait(1500)
  assert.deepEqual(visits,['profile=original','profile=original'])
  assert.equal(child.exitCode,null)
  console.log('PASS native window survived and WebView2 recovered once with the original cookie')
  await stopRenderer()
  await wait(3000)
  assert.equal(child.exitCode,null)
  const title = execFileSync('powershell.exe',['-NoProfile','-Command',
    '(Get-Process -Id '+child.pid+').MainWindowTitle'],{windowsHide:true,encoding:'utf8'})
  assert.match(title,/page crashed/i)
  assert.equal(visits.length,2)
  console.log('PASS second failure stopped at manual reload')
} finally {
  if (child.exitCode===null) {
    const quit = spawn('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+child.pid+').CloseMainWindow()'],{windowsHide:true})
    await once(quit,'exit')
    if (child.exitCode===null) await once(child,'exit',{signal:AbortSignal.timeout(20000)}).catch(()=>child.kill())
  }
  server.close()
}
