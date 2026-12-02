#!/usr/bin/env python3
"""Controlled DNS + HTTP/TLS target fixture. All hostnames stay in an internal Docker network."""
import collections,http.server,json,pathlib,socket,socketserver,ssl,struct,threading,time
BASE=pathlib.Path('/fixture'); IP=socket.gethostbyname(socket.gethostname());lock=threading.Lock()
stats={'tcp_active':0,'tcp_max':0,'requests':0,'dns_queries':0,'dns_nxdomain':0,'tls_failed':0,'body_bytes_sent':0,'profiles':collections.Counter()}
def mode():
 try:return (BASE/'mode').read_text().strip()
 except OSError:return 'normal'
def index(host):
 try:return int(host.split('.')[0][1:])
 except (ValueError,IndexError):return -1
class DNS(socketserver.BaseRequestHandler):
 def handle(self):
  data,sock=self.request
  try:
   offset=12;labels=[]
   while data[offset]:
    n=data[offset];labels.append(data[offset+1:offset+1+n].decode('ascii'));offset+=n+1
   offset+=1;kind,klass=struct.unpack('!HH',data[offset:offset+4]);question=data[12:offset+4];host='.'.join(labels)
   recognized=host.endswith('.pilot.test') and 0<=index(host)<50
   nx=not recognized or (mode()=='mixed' and index(host)==33)
   answer=recognized and not nx and kind==1
   flags=0x8183 if nx else 0x8180
   response=data[:2]+struct.pack('!HHHHH',flags,1,int(answer),0,0)+question
   if answer:response+=b'\xc0\x0c'+struct.pack('!HHIH',1,1,1,4)+socket.inet_aton(IP)
   sock.sendto(response,self.client_address)
   with lock:stats['dns_queries']+=1;stats['dns_nxdomain']+=int(nx)
  except (ValueError,IndexError,UnicodeError,struct.error):pass
class ThreadUDP(socketserver.ThreadingMixIn,socketserver.UDPServer):daemon_threads=True;allow_reuse_address=True
class Handler(http.server.BaseHTTPRequestHandler):
 protocol_version='HTTP/1.1'
 def log_message(self,*a):pass
 def do_GET(self):
  host=self.headers.get('Host','');i=index(host);m=mode()
  if self.server.server_port==8081:
   with lock:payload=json.dumps(stats).encode()
   self.send_response(200);self.send_header('Content-Length',str(len(payload)));self.end_headers();self.wfile.write(payload);return
  profile='timeout' if m=='all_slow' or (m!='normal' and i>=45) else 'slow' if m!='normal' and i>=35 else 'large' if m!='normal' and i==34 else 'fast'
  with lock:stats['requests']+=1;stats['profiles'][profile]+=1
  try:
   if profile=='slow':time.sleep(4)
   length=30 if profile=='timeout' else 2*1024*1024 if profile=='large' else 2
   self.send_response(200);self.send_header('Content-Length',str(length));self.send_header('Content-Type','text/plain');self.end_headers()
   if profile=='timeout':
    for _ in range(30):self.wfile.write(b'x');self.wfile.flush();time.sleep(1)
   elif profile=='large':
    for _ in range(32):self.wfile.write(b'x'*65536)
   else:self.wfile.write(b'ok')
   with lock:stats['body_bytes_sent']+=length
  except (BrokenPipeError,ConnectionResetError,TimeoutError,ssl.SSLError):pass
class Server(socketserver.ThreadingMixIn,http.server.HTTPServer):
 daemon_threads=True;allow_reuse_address=True
 def get_request(self):
  s,a=self.socket.accept();s.settimeout(35)
  with lock:stats['tcp_active']+=1;stats['tcp_max']=max(stats['tcp_max'],stats['tcp_active'])
  try:
   if self.server_port==443:s=good.wrap_socket(s,server_side=True)
   return s,a
  except (ssl.SSLError,OSError):
   s.close()
   with lock:stats['tcp_active']-=1;stats['tls_failed']+=1
   raise
 def close_request(self,request):
  request.close()
  with lock:stats['tcp_active']-=1

good=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);good.load_cert_chain(BASE/'leaf.pem',BASE/'leaf.key')
bad=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);bad.load_cert_chain(BASE/'bad.pem',BASE/'leaf.key')
def sni(sock,name,ctx):
 if mode()!='normal' and name and index(name)==32:sock.context=bad
good.set_servername_callback(sni)
for port in [80,443,8081]:threading.Thread(target=Server(('0.0.0.0',port),Handler).serve_forever,daemon=True).start()
threading.Thread(target=ThreadUDP(('0.0.0.0',53),DNS).serve_forever,daemon=True).start()
while True:
 with lock:payload=json.dumps(stats)
 (BASE/'fixture-stats.json').write_text(payload)
 time.sleep(1)
