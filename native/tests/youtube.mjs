// Attach only to the disposable WebView2 profile created by the test runner.
const mode = process.argv[3]
import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import {once} from 'node:events'
import {setTimeout as wait} from 'node:timers/promises'

const profile = join(process.env.LOCALAPPDATA, 'Carbon Native', 'WebView2', 'EBWebView')
let target
for (let i=0; i<45 && !target; i++) {
  await wait(1000)
  try {
    const port = Number(readFileSync(join(profile,'DevToolsActivePort'),'utf8').split('\n')[0])
    const host = '127.0.0.1:' + port
    const pages = await (await fetch('http://' + host + '/json/list')).json()
    target = pages.find(p => p.type === 'page' && p.url.startsWith('https://www.youtube.com/watch?')
      && p.webSocketDebuggerUrl.startsWith('ws://' + host + '/'))
  } catch { /* waiting for the controller */ }
}
if (!target) throw Error('No YouTube WebView2 tab')
const socket = new WebSocket(target.webSocketDebuggerUrl)
try {
  await once(socket, 'open', {signal:AbortSignal.timeout(10000)})
  async function evaluate(id, expression) {
    const result = once(socket,'message',{signal:AbortSignal.timeout(10000)})
    socket.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,returnByValue:true}}))
    const [event] = await result
    return JSON.parse(event.data).result?.result?.value
  }
  if (mode === 'resume') {
    const kept = await evaluate(0, `(() => {
      const v = document.querySelector('#movie_player video')
      return v && v.paused && Math.abs(v.currentTime - v.carbonTestPause) < 0.5
    })()`)
    if (!kept) throw Error('Lost video or paused playback position')
    console.log('PASS paused position preserved')
  }
  const expression = `(() => {
    if (location.hostname !== 'www.youtube.com' || new URLSearchParams(location.search).get('v') !== 'jNQXAC9IVRw') return null
    const v = document.querySelector('#movie_player video')
    if (!v) return null
    v.muted = true
    // Loop before the player can choose another video or return to the home feed.
    if (v.currentTime > 14) v.currentTime = 1
    if (v.paused && ${mode !== 'background'}) v.play().catch(()=>{})
    return {hidden:document.hidden, paused:v.paused, time:v.currentTime, width:v.videoWidth, state:v.readyState, error:v.error?.code,
      frames:v.getVideoPlaybackQuality().totalVideoFrames}
  })()`
  let first
  let passed = false
  let hiddenSeconds = 0
  let previous
  for (let id=1; id<=Number(process.argv[2]); id++) {
    await wait(1000)
    const sample = await evaluate(id, expression)
    if (!sample) continue
    console.log(JSON.stringify(sample))
    if (sample.error) throw Error('Video error ' + sample.error)
    if (mode === 'background') {
      if (sample.paused) throw Error('Video paused while in background')
      if (previous?.hidden && sample.hidden) hiddenSeconds += Math.max(0, sample.time - previous.time)
      previous = sample
      continue
    }
    if (sample.width && sample.state >= 2) {
      if (!first || first.time > sample.time) first = sample
      if (!passed && sample.time > first.time+3 && sample.frames > first.frames) {
        passed = true
        console.log('PASS decoded video')
      }
    }
  }
  if (mode === 'background') {
    if (hiddenSeconds < 18) throw Error('Background playback stalled after ' + hiddenSeconds)
    console.log('PASS background playback', hiddenSeconds.toFixed(1), 's')
  } else if (!passed) {
    const status = await evaluate(10001, `(() => {
      if (location.hostname !== 'www.youtube.com') return 'redirected'
      const video = document.querySelector('#movie_player video')
      return {hidden: document.hidden, player: !!video, ready: video?.readyState,
        network: video?.networkState, time: video?.currentTime, error: video?.error?.code,
        errorScreen: !!document.querySelector('.ytp-error, #error-screen')}
    })()`)
    throw Error('No decoded video progress: ' + JSON.stringify(status))
  }
  if (mode === 'pause') {
    const paused = await evaluate(10000, `(() => {
      const v = document.querySelector('#movie_player video')
      v.pause()
      v.carbonTestPause = v.currentTime
      return v.paused
    })()`)
    if (!paused) throw Error('Could not pause video')
  }
} finally {
  socket.close()
}
