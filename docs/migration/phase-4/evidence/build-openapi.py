from pathlib import Path
import json,copy
root=Path(__file__).resolve().parents[4]
d=json.loads((root/'docs/migration/phase-3/openapi.json').read_text()); d['info']['version']='0.4.0';d['info']['title']='App-Mon-Rust phase 4 implemented API'
s=d['components']['schemas']
def ref(name):return {'$ref':'#/components/schemas/'+name}
def obj(properties,required=()):return {'type':'object','properties':properties,'required':list(required)}
nullable=lambda t:{'type':[t,'null']}
http={k:nullable('string') for k in ['status_text','resolved_ip','http_version','server','content_type','final_url','note','error']}
http.update(reachable={'type':'boolean'},online={'type':'boolean'},status_code=nullable('integer'),latency_ms=nullable('number'),response_size_bytes=nullable('integer'),redirect_count={'type':'integer'},redirect_chain={'type':'array','items':{'type':'string'}},headers={'type':'object','additionalProperties':True})
s['HTTPResult']=obj(http,http)
ssl={k:nullable('string') for k in ['subject','issuer','expiry_date','issued_date','tls_version','cipher_suite','grade','serial_number','note','error']}
ssl.update(valid={'type':'boolean'},verified={'type':['boolean','null']},wildcard={'type':'boolean'},self_signed={'type':'boolean'},days_remaining=nullable('integer'),cipher_bits=nullable('integer'),issuer_detail={'type':'object'},subject_detail={'type':'object'},san_domains={'type':'array','items':{'type':'string'}})
s['SSLResult']=obj(ssl,ssl)
s['DomainCheckResult']=obj({'domain':{'type':'string'},'checked_at':nullable('string'),'http':{'anyOf':[ref('HTTPResult'),{'type':'null'}]},'ssl':{'anyOf':[ref('SSLResult'),{'type':'null'}]},'error':nullable('string'),'monitoring_paused':{'type':'boolean'},'evidence':{'type':'object'},'history_id':{'type':'integer'},'job_id':{'type':'string','format':'uuid'},'stale':{'type':'boolean'}},['domain','checked_at','http','ssl','error','monitoring_paused'])
s['JobAccepted']=obj({'job_id':{'type':'string','format':'uuid'},'kind':{'const':'monitoring'},'status':{'enum':['pending','running','completed','failed','cancelled']},'submitted_at':{'type':'string'},'status_url':{'type':'string'},'request_id':{'type':'string'}},['job_id','kind','status','submitted_at','status_url','request_id'])
s['MonitoringSubmit']=obj({'domains':{'type':'array','minItems':1,'maxItems':50,'items':{'type':'string'}},'timeout_seconds':{'type':'integer','minimum':1,'maximum':20,'default':20},'tls_port':{'type':'integer','minimum':1,'maximum':65535,'default':443},'override_pause':{'type':'boolean','default':False}},['domains']);s['MonitoringSubmit']['additionalProperties']=False
for name in ['Domain','DomainUpdate']:
 s[name]['properties'].update(allow_http_fallback={'type':'boolean','default':False},health_policy={'enum':['legacy_lt500','healthy_2xx3xx'],'default':'legacy_lt500'})
s['Domain']['properties']['managed']={'type':'boolean'}
def response(schema,description='Persisted result'):
 return {'description':description,'content':{'application/json':{'schema':schema}}}
def param(name,type='string',where='query',required=False,**kwargs):return {'name':name,'in':where,'required':required,'schema':{'type':type,**kwargs}}
def operation(path,method,role,schema,params=(),body=None,status='200'):
 o={'summary':method.upper()+' '+path,'x-role':role,'security':[{'bearerAuth':[]}],'responses':{status:response(schema)},'parameters':list(params)}
 for code in ['401','403','404','409','422','429','503']:o['responses'][code]=response(ref('Error'),'Sanitized error')
 if body:o['requestBody']={'required':True,'content':{'application/json':{'schema':body}}}
 d['paths'].setdefault(path,{})[method]=o;return o
operation('/jobs/monitoring','post','admin',ref('JobAccepted'),[param('Idempotency-Key',where='header',required=True,minLength=1,maxLength=128)],ref('MonitoringSubmit'),'202')
operation('/jobs/{job_id}','get','owner/admin',{'type':'object'},[param('job_id',where='path',required=True,format='uuid')])
o=operation('/check/{domain}','get','admin',ref('DomainCheckResult'),[param('domain',where='path',required=True),param('port','integer',minimum=1,maximum=65535),param('timeout','number',minimum=1,maximum=20),param('override_pause','boolean')]);o['deprecated']=True;o['responses']['202']=response(ref('JobAccepted'))
o=operation('/check/bulk','post','admin',ref('JobAccepted'),body=obj({'domains':s['MonitoringSubmit']['properties']['domains'],'timeout':{'type':'number','minimum':1,'maximum':20}},['domains']),status='202');o['deprecated']=True
operation('/monitor/trigger','post','admin',ref('JobAccepted'),status='202')
history=obj({'total':nullable('integer'),'has_more':{'type':'boolean'},'limit':{'type':'integer'},'offset':{'type':'integer'},'results':{'type':'array','maxItems':1000,'items':ref('DomainCheckResult')}},['total','has_more','limit','offset','results'])
operation('/history','get','user/admin',history,[param('domain'),param('job_id',format='uuid'),param('limit','integer',minimum=1,maximum=1000,default=100),param('offset','integer',minimum=0,maximum=100000,default=0),param('with_total','boolean',default=False)])
operation('/history/stats','get','user/admin',{'type':'object'},[param('domain')])
operation('/history/daily-summary','get','user/admin',{'type':'object'},[param('domain',required=True),param('year','integer',minimum=1970,maximum=9998)])
for path in ['/monitor/results','/monitor/results/summary']:operation(path,'get','user/admin',{'type':'object'})
operation('/monitor/results/{domain}','get','user/admin',ref('DomainCheckResult'),[param('domain',where='path',required=True)])
s['JobDetail']=obj({'job_id':{'type':'string','format':'uuid'},'kind':{'const':'monitoring'},'status':s['JobAccepted']['properties']['status'],'submitted_at':{'type':'string'},'finished_at':nullable('string'),'progress':obj({k:{'type':'integer','minimum':0} for k in ['total','completed','failed']},['total','completed','failed']),'request_id':{'type':'string'},'error_code':nullable('string'),'result':{'anyOf':[ref('DomainCheckResult'),{'type':'null'}]},'results':{'type':'array','maxItems':50,'items':obj({'domain':{'type':'string'},'status':s['JobAccepted']['properties']['status'],'error_code':nullable('string'),'result_url':nullable('string'),'result':{'anyOf':[ref('DomainCheckResult'),{'type':'null'}]}},['domain','status','error_code','result_url','result'])}},['job_id','kind','status','submitted_at','finished_at','progress','request_id','results'])
s['HistoryStats']=obj({**{k:{'type':'integer','minimum':0} for k in ['total','online','offline']},'avg_latency':nullable('number'),'uptime_pct':nullable('number')},['total','online','offline','avg_latency','uptime_pct'])
s['DailySummary']=obj({'domain':{'type':'string'},'year':{'type':'integer'},'days':{'type':'array','maxItems':366,'items':obj({'date':{'type':'string','format':'date'},**{k:{'type':'integer','minimum':0} for k in ['total','online','offline']},'uptime_pct':{'type':'number'},'avg_latency_ms':{'type':'number'}},['date','total','online','offline','uptime_pct','avg_latency_ms'])}},['domain','year','days'])
s['MonitorResults']=obj({'total':{'type':'integer','minimum':0,'maximum':1000},'results':{'type':'array','maxItems':1000,'items':ref('DomainCheckResult')}},['total','results'])
for path,name in [('/jobs/{job_id}','JobDetail'),('/history/stats','HistoryStats'),('/history/daily-summary','DailySummary'),('/monitor/results','MonitorResults')]:d['paths'][path]['get']['responses']['200']=response(ref(name))
out=root/'docs/migration/phase-4/openapi.json';out.write_text(json.dumps(d,indent=2)+'\n')
print(len(d['paths']),'paths;',sum(len(x) for x in d['paths'].values()),'operations')
