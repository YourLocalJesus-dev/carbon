// WebView2 can suspend muted media. A silent video may still be playing.
(() => {
    if (!document.hidden || document.pictureInPictureElement ||
        navigator.mediaSession?.playbackState === 'playing') return false
    const player = document.querySelector('#movie_player video')
    if (!player || (!player.paused && !player.ended)) return false
    return [...document.querySelectorAll('audio,video')].every(media =>
        !media.srcObject && (media.paused || media.ended))
})()
