// Node 22+. Only the disposable child profile exposes a loopback debugging port.
import {spawn} from 'node:child_process'
import {mkdtempSync, readFileSync, writeFileSync} from 'node:fs'
import {resolve, join} from 'node:path'
import {setTimeout as wait} from 'node:timers/promises'
import {once} from 'node:events'

const folder = mkdtempSync(resolve('.local', 'techfoundry-'))
console.log('Testing in', folder)
const child = spawn(resolve(process.argv[2]), ['https://techfoundry.in/'], {
  env: {...process.env, LOCALAPPDATA: folder,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1'},
  stdio: 'inherit'
})
let socket
try {
  let target
  for (let i = 0; i < 90 && !target; i++) {
    await wait(1000)
    if (child.exitCode !== null) throw Error('Native exited ' + child.exitCode)
    try {
      const port = Number(readFileSync(join(folder, 'Carbon Native', 'WebView2', 'EBWebView', 'DevToolsActivePort'), 'utf8').split('\n')[0])
      const base = '127.0.0.1:' + port
      const pages = await (await fetch('http://' + base + '/json/list')).json()
      target = pages.find(p => p.type === 'page' && /^https:\/\/(www\.)?techfoundry\.in\//.test(p.url)
        && p.webSocketDebuggerUrl.startsWith('ws://' + base + '/'))
    } catch { /* profile starting */ }
  }
  if (!target) throw Error('No TechFoundry WebView2 target')
  socket = new WebSocket(target.webSocketDebuggerUrl)
  await once(socket, 'open', {signal: AbortSignal.timeout(10000)})
  let id = 0
  function send(method, params = {}) {
    return new Promise((ok, fail) => {
      const seq = ++id
      const timer = setTimeout(() => fail(Error(method + ' timed out')), 30000)
      function receive(event) {
        const msg = JSON.parse(event.data)
        if (msg.id !== seq) return
        clearTimeout(timer)
        socket.removeEventListener('message', receive)
        if (msg.error || msg.result.exceptionDetails) fail(Error(event.data))
        else ok(msg.result)
      }
      socket.addEventListener('message', receive)
      socket.send(JSON.stringify({id: seq, method, params}))
    })
  }
  // Observe contexts the site creates itself, never call getContext on a blank canvas.
  await send('Page.enable')
  await send('Runtime.enable')
  socket.addEventListener('message', event => {
    const {method,params} = JSON.parse(event.data)
    if (method === 'Runtime.exceptionThrown') console.log(params.exceptionDetails.exception?.description?.slice(0,300))
  })
  await send('Page.addScriptToEvaluateOnNewDocument', {runImmediately:true,source: `{
    const contexts = new Set()
    const original = HTMLCanvasElement.prototype.getContext
    HTMLCanvasElement.prototype.getContext = function (...args) {
      const gl = original.apply(this, args)
      if (gl && gl.drawArrays) contexts.add(gl)
      return gl
    }
    let draws = 0
    for (const proto of [WebGLRenderingContext.prototype, WebGL2RenderingContext.prototype])
      for (const key of ['drawArrays','drawElements','drawArraysInstanced','drawElementsInstanced']) {
        const draw = proto[key]
        if (draw) proto[key] = function (...args) { contexts.add(this); draws++; return draw.apply(this,args) }
      }
    window.carbonSample = () => ({draws, y: scrollY, title: document.title, visibility: document.visibilityState,
      contexts: Array.from(contexts, gl => {
        const ext = gl.getExtension('WEBGL_debug_renderer_info')
        return [gl.getParameter(gl.VERSION), ext && gl.getParameter(ext.UNMASKED_RENDERER_WEBGL),
          gl.drawingBufferWidth, gl.drawingBufferHeight, gl.isContextLost()]
      })})
  }`})
  async function sample(label) {
    const {result} = await send('Runtime.evaluate', {expression: 'window.carbonSample?.() ?? [location.href,document.title,document.readyState,document.visibilityState,document.body?.innerText.slice(0,180)]',returnByValue:true})
    console.log(label, result.value)
    const {data} = await send('Page.captureScreenshot', {format:'jpeg',quality:80})
    writeFileSync(join(folder,label+'.jpg'),Buffer.from(data,'base64'))
    return result.value
  }
  for (let i=0; i<60; i++) {
    await wait(1000)
    const {result} = await send('Runtime.evaluate', {expression:'window.carbonSample?.().draws > 50'})
    if (result.value) break
  }
  await wait(5000)
  const before = await sample('before')
  for (let i=0; i<6; i++) {
    await send('Input.dispatchMouseEvent',{type:'mouseWheel', x:200,y:200, deltaX:0,deltaY:120})
    await wait(200)
  }
  await wait(3000)
  const after = await sample('after')
  if (!before || !after || after.visibility !== 'visible' || !(after.draws > before.draws) || !(after.y > before.y)
    || !after.contexts.some(([, ,w,h,lost]) => w && h && !lost)) throw Error('No active WebGL rendering')
  console.log('PASS live WebView2 WebGL draws')
} finally {
  socket?.close()
  if (child.exitCode === null) {
    const quit = spawn('powershell.exe', ['-NoProfile','-Command','(Get-Process -Id '+child.pid+').CloseMainWindow()'],{windowsHide:true})
    await once(quit,'exit')
    if (child.exitCode === null) await once(child,'exit',{signal:AbortSignal.timeout(30000)}).catch(()=>child.kill())
  }
}
