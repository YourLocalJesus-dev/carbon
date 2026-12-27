// Only loaded by the test runner in a disposable profile. No network access.
let tick = 0;
setInterval(() => {
    const v = document.querySelector("video");
    const count = document.querySelectorAll("a[href*='watch?v=']").length;
    const error = !!document.querySelector(".ytp-error-content-wrap, ytd-player-error-message-renderer");
    let title = "Probe " + (++tick) + " links " + count;
    if (v) {
        if (v.paused && !v.ended && !v.error && tick < 25) {
            v.muted = true;
            v.play().catch(() => {});
        }
        title += " time " + Math.floor(v.currentTime * 1000) + " width " + v.videoWidth +
                 " state " + v.readyState + " error " + (v.error?.code || 0);
    }
    document.title = title + (error ? " player-error" : "");
}, 1000);
