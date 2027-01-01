import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const script = readFileSync(new URL('../browser/src/tabs/compat/paused_video.js', import.meta.url), 'utf8')

function canRest({ hidden = true, pip = null, state = 'paused', video = { paused: true }, extra = [] } = {}) {
  const document = {
    hidden, pictureInPictureElement: pip,
    querySelector: () => video,
    querySelectorAll: () => [video, ...extra]
  }
  return runInNewContext(script, { document, navigator: { mediaSession: { playbackState: state } } })
}

assert.equal(canRest(), true)
assert.equal(canRest({ video: { ended: true } }), true)
for (const sample of [
  { hidden: false },
  { pip: {} },
  { video: null },
  { state: 'playing' },
  { video: { paused: false, muted: true } },
  { extra: [{ paused: false }] },
  { video: { paused: true, srcObject: {} } }
]) assert.equal(canRest(sample), false, JSON.stringify(sample))
console.log('PASS paused video, playback, visibility, picture-in-picture and streams')
