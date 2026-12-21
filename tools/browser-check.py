"""Run from the project folder with python tools/browser-check.py."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
import io
import math
import struct
import wave

def tone():
    output = io.BytesIO()
    with wave.open(output, "wb") as wav:
        wav.setparams((1, 2, 22050, 0, "NONE", "NONE"))
        wav.writeframes(b"".join(struct.pack("<h", int(1500 * math.sin(i * math.tau * 330 / 22050)))
                                  for i in range(22050 * 8)))
    return output.getvalue()

AUDIO = tone()
VIDEO = (Path(__file__).resolve().parents[1] / "desktop/tests/check.webm").read_bytes()
MEDIA = (Path(__file__).resolve().parents[1] / "desktop/tests/media.html").read_bytes()


PAGE = (Path(__file__).resolve().parents[1] / "desktop/tests/browser.html").read_bytes()
SAMPLE = b"Carbon file check\n"

class Handler(BaseHTTPRequestHandler):
    def reply(self, status, content, mime="text/plain", attachment=False):
        self.send_response(status)
        self.send_header("Content-Type", mime + ("; charset=utf-8" if mime.startswith("text/") else ""))
        self.send_header("Content-Length", str(len(content)))
        if attachment:
            self.send_header("Content-Disposition", 'attachment; filename="carbon-check.txt"')
        self.end_headers()
        self.wfile.write(content)

    def do_GET(self):
        if self.path == "/":
            self.reply(200, PAGE, "text/html")
        elif self.path == "/media":
            self.reply(200, MEDIA, "text/html")
        elif self.path == "/tone.wav":
            self.reply(200, AUDIO, "audio/wav")
        elif self.path == "/video.webm":
            self.reply(200, VIDEO, "video/webm")
        elif self.path == "/sample.txt":
            self.reply(200, SAMPLE, attachment=True)
        else:
            self.reply(404, b"Not found")

    def do_POST(self):
        if self.path != "/submit":
            return self.reply(404, b"Not found")
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length <= 1024 * 1024:
            return self.reply(413, b"Use the small sample file.")
        data = self.rfile.read(length)
        if not all(x in data for x in [b'name="name"', b'name="colour"', b'name="file"', SAMPLE.strip()]):
            return self.reply(400, b"Please use the downloaded sample file.")
        self.reply(200, b"Form and sample file received. No files saved.")

if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv)>1 else 8766), Handler) as server:
        print(f"http://127.0.0.1:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
