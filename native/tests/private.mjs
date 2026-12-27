// Verify HTTP routing and storage isolation without contacting an external site.
import {createServer} from 'node:http'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync} from 'node:fs'
import {resolve} from 'node:path'
import {setTimeout as wait} from 'node:timers/promises'
import assert from 'node:assert/strict'

const folder = mkdtempSync(resolve('.local','isolation-'))
const server = createServer((req,res) => {
  res.setHeader('Content-Type','text/html')
  res.setHeader('Cache-Control','no-store')
  res.end(`<script>
    const previous = localStorage.getItem('test')
    const cookie = document.cookie
    const value = location.pathname.slice(1)
    localStorage.setItem('test',value)
    document.cookie = 'test='+value+'; Max-Age=3600; path=/'
    fetch('/result?'+new URLSearchParams({value,previous,cookie,webview:!!window.chrome?.webview}))
  </script>`)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const url = 'http://127.0.0.1:'+server.address().port
async function check(name,expected,privateMode) {
  const report = new Promise(resolve => {
    function receive(req) {
      const result = new URL(req.url,url)
      if (result.pathname !== '/result' || result.searchParams.get('value') !== name) return
      server.off('request',receive)
      resolve(Object.fromEntries(result.searchParams))
    }
    server.on('request',receive)
  })
  const child = spawn(resolve(process.argv[2]), [...(privateMode ? ['--private'] : []),url+'/'+name],
    {env:{...process.env,LOCALAPPDATA:folder},stdio:'ignore'})
  try {
    const result = await Promise.race([report,wait(30000,null,{ref:false})])
    assert.ok(result,'Missing HTTP report for '+name)
    assert.equal(result.webview,'true')
    assert.equal(result.previous,expected ?? 'null')
    assert.equal(result.cookie,expected ? 'test='+expected : '')
    console.log('PASS',name)
  } finally {
    if (child.exitCode === null) {
      const quit = spawn('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+child.pid+').CloseMainWindow()'],{windowsHide:true})
      await once(quit,'exit')
      if (child.exitCode === null) await once(child,'exit',{signal:AbortSignal.timeout(20000)}).catch(()=>child.kill())
    }
    await wait(2000)
  }
}
try {
  await check('regular',null,false)
  await check('private',null,true)
  await check('privateAgain',null,true)
  await check('regularAgain','regular',false)
} finally {
  server.close()
}
