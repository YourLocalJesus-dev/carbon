// Local-only multi-tab test. No remote debugging or user profile required.
import {spawn, execFileSync} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync} from 'node:fs'
import {createServer} from 'node:http'
import {resolve} from 'node:path'
import {setTimeout as wait} from 'node:timers/promises'
import assert from 'node:assert/strict'

const exe = resolve(process.argv[2])
const count = Number(process.argv[3] ?? 10)
assert.ok(Number.isInteger(count) && count >= 2 && count <= 30)
const profile = mkdtempSync(resolve('.local','tabs-'))
const opts = {env:{...process.env, LOCALAPPDATA:profile},stdio:'ignore'}
const states = new Map()
const server = createServer((req,res)=>{
  const request = new URL(req.url,'http://localhost')
  const id = Number(request.searchParams.get('tab'))
  res.setHeader('Cache-Control','no-store')
  if (request.pathname==='/state') {
    const seq = Number(request.searchParams.get('seq'))
    if ((states.get(id)?.seq ?? -1)<seq) states.set(id,{seq,state:request.searchParams.get('state')})
    return res.end('ok')
  }
  res.setHeader('Content-Type','text/html')
  res.end(`<title>Tab ${id}</title><body style="background:#202020;color:white">Tab ${id}
    <script>
    let seq=0
    function report() {
      if (window.chrome?.webview) fetch('/state?tab=${id}&seq='+seq+++'&state='+document.visibilityState)
    }
    document.addEventListener('visibilitychange',report)
    report()
    </script>`)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const page = n => 'http://127.0.0.1:'+server.address().port+'/?tab='+n
const main = spawn(exe,[page(1)],opts)
const visible = () => [...states].filter(([,v])=>v.state==='visible').map(([id])=>id)
function sample(n) {
  // Count the isolated browser and only its WebView2 descendants.
  const script = `
    $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'carbon-native%' OR Name LIKE 'msedgewebview2%'")
    $ids = @(${main.pid})
    do {
      $new = @($rows | Where-Object { $_.CreatingProcessID -in $ids -and $_.IDProcess -notin $ids } | Select-Object -ExpandProperty IDProcess)
      $ids += $new
    } while ($new.Count)
    $group = @($rows | Where-Object { $_.IDProcess -in $ids })
    if ($group.Count -lt 2) {throw 'No renderer process found'}
    [math]::Round(($group | Measure-Object WorkingSetPrivate -Sum).Sum/1MB,1)
  `
  const mb = execFileSync('powershell.exe',['-NoProfile','-Command',script],{windowsHide:true,encoding:'utf8'})
  console.log(n,'tabs:',mb.trim(),'MiB private working set')
}
try {
  for (let n=1;n<=count;n++) {
    if (n>1) {
      const relay = spawn(exe,[page(n)],opts)
      const [exit] = await once(relay,'exit',{signal:AbortSignal.timeout(15000)}).catch(e=>{relay.kill();throw e})
      assert.equal(exit,0)
    }
    for(let i=0;i<200 && (states.size!==n || visible().length!==1 || visible()[0]!==n);i++) {
      assert.equal(main.exitCode,null)
      await wait(100)
    }
    assert.equal(states.size,n,'Missing WebView2 tab')
    assert.deepEqual(visible(),[n])
    if (n===1 || n===count) {
      await wait(4000)
      sample(n)
      assert.deepEqual(visible(),[n])
    }
  }
  assert.equal(main.exitCode,null)
  console.log('PASS all tabs loaded and only the active tab remained visible')
} finally {
  server.close()
  if (main.exitCode===null) {
    const quit = spawn('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+main.pid+').CloseMainWindow()'],{windowsHide:true})
    await once(quit,'exit')
    if (main.exitCode===null) await once(main,'exit',{signal:AbortSignal.timeout(20000)}).catch(()=>main.kill())
  }
}
