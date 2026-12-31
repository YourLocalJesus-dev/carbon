"""Run live Servo checks in disposable Windows profiles, without a debugger."""
from pathlib import Path
from ctypes import create_unicode_buffer
import json
import os
import subprocess
import sys
import tempfile
import time

from window_fixture import user, window

SITES = {
    "youtube": "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    "techfoundry": "https://techfoundry.in/",
}

# Only installed for this invocation. Read the page's own video and rendering
# counters, reporting a short sample via the temporary window's title.
SCRIPT = r"""
(() => {
  if (!navigator.userAgent.includes('Servo/')) return;
  const video = location.hostname === 'www.youtube.com';
  if (video && new URLSearchParams(location.search).get('v') !== 'jNQXAC9IVRw') return;
  let draws = 0, gl, tick = 0, problem = '';
  if (!video) {
    for (const api of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
      if (!api) continue;
      for (const name of ['drawArrays','drawElements','drawArraysInstanced','drawElementsInstanced']) {
        const orig = api.prototype[name];
        if (orig) api.prototype[name] = function (...args) {
          gl = this;
          draws++;
          return orig.apply(this,args);
        };
      }
    }
  }
  setInterval(() => {
    const sample = {tick: ++tick, ready: document.readyState};
    if (video) {
      const v = document.querySelector('#movie_player video');
      sample.video = !!v;
      if (v) {
        v.muted = true;
        if (v.currentTime > 14) v.currentTime = 1;
        if (v.paused) v.play()?.catch(e => problem = e.name);
        Object.assign(sample, {t:v.currentTime, w:v.videoWidth, h:v.videoHeight,
          state:v.readyState, error:v.error?.code || problem, frames:v.getVideoPlaybackQuality?.().totalVideoFrames});
      }
    } else {
      // The hero can legitimately pause when scrolled outside the viewport.
      if (tick === 15 || tick === 35) scrollBy(0, 600);
      if (tick === 19 || tick === 39) scrollTo(0, 0);
      const bounds = gl?.canvas.getBoundingClientRect();
      Object.assign(sample, {draws, y:scrollY, bottom:bounds?.bottom, canvases:document.querySelectorAll('canvas').length,
        w:gl?.drawingBufferWidth, h:gl?.drawingBufferHeight, lost:gl?.isContextLost()});
    }
    document.title = 'P8 ' + JSON.stringify(sample);
  }, 1000);
})();
"""


def check(exe, name, url):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        data = Path(folder) / "Carbon Native"
        data.mkdir()
        (data / "settings.json").write_text('{"prefer_servo":true}')
        extension = Path(folder) / "observer"
        extension.mkdir()
        (extension / "manifest.json").write_text(json.dumps({
            "manifest_version": 3, "version": "1.0", "name": "Carbon live test",
            "content_scripts": [{
                "matches": [url.split("?", 1)[0] + "*"] + (
                    ["https://www.techfoundry.in/*"] if name == "techfoundry" else []),
                "js": ["observe.js"], "run_at": "document_start", "world": "MAIN"
            }]
        }))
        (extension / "observe.js").write_text(SCRIPT)
        print("Checking Servo", url, flush=True)
        proc = subprocess.Popen([exe, "--extension", str(extension), url],
                                env={**os.environ, "LOCALAPPDATA": folder})
        try:
            handle = window(proc, "Carbon Native")
            title = create_unicode_buffer(600)
            first = None
            progressed = 0
            previous = ""
            for _ in range(75):
                time.sleep(1)
                if proc.poll() is not None:
                    raise RuntimeError(f"Exited with {proc.returncode}")
                user.GetWindowTextW(handle, title, len(title))
                if title.value == previous:
                    continue
                previous = title.value
                print(name, previous[:280], flush=True)
                if not previous.startswith("P8 {"):
                    continue
                sample, _ = json.JSONDecoder().raw_decode(previous[3:])
                if not sample.get("w") or not sample.get("h"):
                    continue
                if name == "youtube":
                    if first and sample["state"] >= 2 and sample.get("frames", 0) > first.get("frames", 0):
                        # Ignore backward jumps when looping the short clip.
                        progressed += max(0, min(2, sample["t"] - first["t"]))
                    first = sample
                    if progressed >= 20:
                        return True
                elif sample["draws"] and not sample["lost"]:
                    if not first:
                        first = sample
                    if sample["y"] > first["y"]:
                        progressed = sample["draws"]
                    elif progressed and sample["draws"] > progressed + 50 and sample["bottom"] > 0:
                        return True
            return False
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(20)


if __name__ == "__main__":
    failed = []
    for name in sys.argv[2:] or SITES:
        try:
            if check(str(Path(sys.argv[1]).resolve()), name, SITES[name]):
                print("PASS Servo", name, flush=True)
                continue
        except Exception as error:
            print(error, flush=True)
        failed.append(name)
        print("FAIL Servo", name, flush=True)
    sys.exit(bool(failed))
