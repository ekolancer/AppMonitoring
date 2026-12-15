import http.server,ssl,threading
class Handler(http.server.BaseHTTPRequestHandler):
 def do_GET(self):
  status=200 if self.path=='/' else 404
  self.send_response(status)
  self.send_header('Content-Type','text/plain');self.send_header('X-Content-Type-Options','nosniff');self.send_header('X-Frame-Options','DENY');self.end_headers();self.wfile.write(b'Controlled AppMon internal smoke target\n')
 def do_HEAD(self): self.do_GET()
 def log_message(self,*args):pass
plain=http.server.ThreadingHTTPServer(('0.0.0.0',80),Handler)
https=http.server.ThreadingHTTPServer(('0.0.0.0',443),Handler)
c=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);c.load_cert_chain('/fixture/cert.pem','/fixture/key.pem');https.socket=c.wrap_socket(https.socket,server_side=True)
threading.Thread(target=plain.serve_forever,daemon=True).start();https.serve_forever()
