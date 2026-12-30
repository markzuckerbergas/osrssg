"""Static server that behaves like GitHub Pages for the things that matter here:
gzip level 5 when the client accepts it, Cache-Control: max-age=600, ETag + 304, application/wasm.
Standard library only; binds 127.0.0.1.
usage: python3 web/tools/serve.py <dir> <port> [--no-gzip]      e.g. python3 web/tools/serve.py web 8080"""
import gzip, hashlib, os, sys
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

ROOT = os.path.abspath(sys.argv[1]); PORT = int(sys.argv[2]); GZIP = '--no-gzip' not in sys.argv
CACHE = {}
TYPES = {'.wasm': 'application/wasm', '.js': 'text/javascript', '.html': 'text/html; charset=utf-8',
         '.glb': 'model/gltf-binary', '.json': 'application/json', '.png': 'image/png', '.ogg': 'audio/ogg'}

class Handler(SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        rel = self.path.split('?')[0].lstrip('/') or 'index.html'
        path = os.path.abspath(os.path.join(ROOT, rel))
        if os.path.commonpath([ROOT, path]) != ROOT or not os.path.isfile(path):
            self.send_error(404); return
        st = os.stat(path); key = (path, st.st_mtime_ns, st.st_size)
        if key not in CACHE:
            raw = open(path, 'rb').read()
            CACHE[key] = (raw, gzip.compress(raw, 5), hashlib.sha1(raw).hexdigest()[:16])
        raw, gz, tag = CACHE[key]
        use_gz = GZIP and 'gzip' in self.headers.get('Accept-Encoding', '')
        etag = ('W/' if use_gz else '') + '"' + tag + '"'
        if self.headers.get('If-None-Match') == etag:
            self.send_response(304); self.send_header('ETag', etag); self.send_header('Cache-Control', 'max-age=600'); self.end_headers(); return
        body = gz if use_gz else raw
        self.send_response(200)
        self.send_header('Content-Type', TYPES.get(os.path.splitext(path)[1], 'application/octet-stream'))
        if use_gz: self.send_header('Content-Encoding', 'gzip')
        self.send_header('Content-Length', str(len(body))); self.send_header('ETag', etag)
        self.send_header('Cache-Control', 'max-age=600'); self.send_header('Vary', 'Accept-Encoding')
        self.end_headers(); self.wfile.write(body)

class Server(ThreadingHTTPServer):
    # The game asks for all its files at once; the default of 5 waiting connections drops some.
    request_queue_size = 128

Server(('127.0.0.1', PORT), Handler).serve_forever()
