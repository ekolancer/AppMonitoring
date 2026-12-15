const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright-core');
const fs = require('fs'); const crypto = require('crypto'); const cp = require('child_process');
const root=process.env.APPMON_UI_TEST_ROOT || '/tmp/appmon-ui-restore', base=process.env.APPMON_UI_TEST_URL || 'http://127.0.0.1:39223';
const fixture=JSON.parse(fs.readFileSync(root+'/install/private/browser-login.json'));
const backup=process.env.APPMON_TEST_BACKUP; if (!backup) throw new Error('APPMON_TEST_BACKUP required');
if (crypto.createHash('sha256').update(fs.readFileSync(backup)).digest('hex') !== '8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0') throw new Error('Unreviewed test backup');
const result={status:'RUNNING',server_accessed:false,checks:{},phases:[],browser_errors:[]};
const started=Date.now(); let browser, page, adminToken, jobId;
function step(name){console.log(JSON.stringify({step:name,elapsed_s:Math.round((Date.now()-started)/1000)}));}
function sql(query,db='appmon') {return cp.execFileSync('docker',['exec','appmon-prod-db-1','psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','appmon','-d',db,'-c',query],{encoding:'utf8',maxBuffer:4194304}).trim();}
function check(key,value){if(!value)throw new Error('Check failed: '+key);result.checks[key]=true;}
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function jsonRequest(path,method='GET',data,token=adminToken,headers={}){
 const resp=await fetch(base+'/api'+path,{method,headers:{...(token?{Authorization:'Bearer '+token}:{}),...(data!==undefined?{'Content-Type':'application/json'}:{}),...headers},...(data!==undefined?{body:Buffer.isBuffer(data)?data:JSON.stringify(data)}:{})});
 const text=await resp.text();let body;try{body=JSON.parse(text)}catch{body=null}return {status:resp.status,body};
}
async function login(real=true,payload){
 await page.getByLabel('Username',{exact:true}).fill(payload?.username||fixture.username);
 await page.getByLabel('Password',{exact:true}).fill(payload?.password||fixture.password);
 const waiting=page.waitForResponse(r=>r.url().endsWith('/api/auth/login')&&r.request().method()==='POST');
 await page.getByRole('button',{name:'Sign In',exact:true}).click();
 const resp=await waiting;check(real?'initial_real_password_login':'restored_fixture_session_accepted',resp.status()===200);
 if(real) {
    const row=JSON.parse(sql("SELECT json_build_object('sub',username,'user_id',user_id,'role',role,'auth_revision',auth_revision) FROM users WHERE username='local_restore_admin'"));
    const env=Object.fromEntries(fs.readFileSync(root+'/install/private/runtime.env','utf8').trim().split('\n').map(x=>{const n=x.indexOf('=');return [x.slice(0,n),x.slice(n+1)]}));
    const kid=env.JWT_ACTIVE_KID,key=Buffer.from(JSON.parse(env.JWT_SIGNING_KEYS_JSON)[kid],'base64'),now=Math.floor(Date.now()/1000);
    const enc=x=>Buffer.from(JSON.stringify(x)).toString('base64url');const data=enc({alg:'HS256',typ:'JWT',kid})+'.'+enc({...row,iat:now,exp:now+3600,iss:'app-mon-rust',aud:'app-mon-dashboard'});
    adminToken=data+'.'+crypto.createHmac('sha256',key).update(data).digest('base64url');
  }
 await page.getByRole('button',{name:'Backup & pemulihan',exact:true}).waitFor({timeout:30000});
 await page.getByRole('button',{name:'Backup & pemulihan',exact:true}).click();
 await page.getByRole('heading',{name:'Pulihkan backup NetWatch',exact:true}).waitFor();
}
(async()=>{
 try{
 browser=await chromium.launch({headless:true});
 page=await browser.newPage({viewport:{width:1440,height:1000}});page.setDefaultTimeout(30000);
 page.on('pageerror',e=>result.browser_errors.push(e.message));
 await page.route('https://fonts.googleapis.com/**',route=>route.abort());
 await page.route('https://fonts.gstatic.com/**',route=>route.abort());
 await page.goto(base,{waitUntil:'domcontentloaded',timeout:60000});await login();step('browser signed in to real local backend');
 await page.getByRole('button',{name:'Global configuration',exact:true}).click();
 await page.getByRole('dialog').getByRole('checkbox',{name:'Izinkan bnpb.go.id dan seluruh subdomainnya',exact:true}).check();
 await page.getByRole('dialog').getByRole('button',{name:'Simpan',exact:true}).click();
 await page.getByRole('dialog').getByText('Konfigurasi tersimpan. Nilai secret tetap tidak ditampilkan.',{exact:true}).waitFor();
 await page.getByRole('dialog').getByRole('button',{name:'Close',exact:true}).click();
 const approvedPolicy=(await jsonRequest('/config')).body.settings.network_policy;
 check('operator_explicitly_approves_bnpb_in_ui',approvedPolicy.domain_suffix_allowlist.some(r=>r.root==='bnpb.go.id'));

 const card=page.locator('section').filter({has:page.getByRole('heading',{name:'Pulihkan backup NetWatch',exact:true})});
 check('single_dump_input_no_manifest',await card.locator('input[type=file]').count()===1);
 await card.getByLabel('File backup NetWatch (.dump)',{exact:true}).setInputFiles(backup);
 check('trust_required_in_ui',await card.getByRole('button',{name:'Periksa dan pulihkan',exact:true}).isDisabled());
 await card.getByRole('checkbox').check();
 const acceptedWait=page.waitForResponse(r=>r.url().endsWith('/api/backup/netwatch')&&r.request().method()==='POST',{timeout:120000});
 await card.getByRole('button',{name:'Periksa dan pulihkan',exact:true}).click();
 const accepted=await acceptedWait;check('binary_upload_via_frontend_accepted',accepted.status()===202);
 const job=(await jsonRequest('/backup/netwatch')).body.job;jobId=job.job_id;result.job_id=jobId;
 check('generated_job_id',/^[0-9a-f-]{36}$/.test(jobId));step('one dump uploaded through UI; restore running');
 const duplicate=await jsonRequest('/backup/netwatch','POST',Buffer.from('PGDMPbroken'),adminToken,{'Content-Type':'application/octet-stream','X-Backup-Filename':'second.dump','X-Backup-Trusted':'true'});
 check('parallel_restore_rejected',duplicate.status===409);
 await page.reload();await login();
 const resumed=await jsonRequest('/backup/netwatch');check('reload_resumes_same_restore',resumed.body.job?.job_id===jobId);
 await page.setViewportSize({width:390,height:844});
 check('mobile_no_horizontal_overflow',await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth));
 await card.screenshot({path:root+'/restore-mobile.png'});await page.setViewportSize({width:1440,height:1000});
 const deadline=Date.now()+1800000;
 while(Date.now()<deadline){
  const state=await jsonRequest('/backup/netwatch/'+jobId);check('status_endpoint_available',state.status===200);
  if(!result.phases.includes(state.body.phase)){result.phases.push(state.body.phase);step('restore phase '+state.body.phase);}
  if(state.body.phase==='failed')throw new Error('Restore worker failed: '+state.body.error_code);
  if(state.body.phase==='ready'){result.restore_result=state.body.result;break;}
  await sleep(4000);
 }
 check('restore_ready',result.restore_result?.history_rows===1563984);
 await card.getByRole('button',{name:'Gunakan data hasil restore',exact:true}).waitFor({timeout:15000});
 check('ui_verified_history_count',await card.getByText('1.563.984',{exact:true}).isVisible());
 await card.screenshot({path:root+'/restore-ready-desktop.png'});
 check('source_active_history_not_overwritten_before_confirmation',sql('SELECT count(*) FROM check_history')==='1');
 const database=result.restore_result.database;check('owned_candidate_name',/^appmon_restore_ui_[0-9a-f]{32}$/.test(database));
 check('candidate_count_matches_backup',sql('SELECT count(*) FROM check_history',database)==='1563984');
 const historyHash=sql("SELECT coalesce(sum(hashtextextended(to_jsonb(h)::text,0)::numeric),0) FROM check_history h WHERE result_json IS NULL",database);
 step('verified full old-history hash before activation');
 const envBefore=crypto.createHash('sha256').update(fs.readFileSync(root+'/install/private/runtime.env')).digest('hex');
 await card.getByRole('button',{name:'Gunakan data hasil restore',exact:true}).click();
 await page.getByRole('dialog').getByRole('button',{name:'Ya, gunakan data ini',exact:true}).click();step('activation confirmed in UI');
 let health;
 for(let i=0;i<120;i++){
  try{health=(await jsonRequest('/health/ready','GET',undefined,null)).body;if(health?.restore_id===jobId)break}catch{}
  await sleep(1000);
 }
 check('backend_restarted_on_verified_database',health?.restore_id===jobId);
 check('runtime_keys_unchanged',crypto.createHash('sha256').update(fs.readFileSync(root+'/install/private/runtime.env')).digest('hex')===envBefore);
 check('previous_database_retained',sql('SELECT count(*) FROM check_history')==='1');
 await page.getByLabel('Username',{exact:true}).waitFor({timeout:45000});
 check('relogin_message_visible',(await page.locator('body').innerText()).includes('backup NetWatch'));
 // NetWatch passwords are intentionally unknown. The post-restore session uses the fixture's
 // unchanged key and a real restored admin identity; restore endpoints/data are never mocked.
 const account=JSON.parse(sql("SELECT json_build_object('sub',username,'user_id',user_id,'role',role,'auth_revision',auth_revision) FROM users WHERE is_active AND role='admin' ORDER BY username LIMIT 1",database));
 const env=Object.fromEntries(fs.readFileSync(root+'/install/private/runtime.env','utf8').trim().split('\n').map(x=>{const n=x.indexOf('=');return [x.slice(0,n),x.slice(n+1)]}));
 const kid=env.JWT_ACTIVE_KID;const key=Buffer.from(JSON.parse(env.JWT_SIGNING_KEYS_JSON)[kid],'base64');const now=Math.floor(Date.now()/1000);
 const claims={...account,iat:now,exp:now+900,iss:'app-mon-rust',aud:'app-mon-dashboard'};
 const encode=x=>Buffer.from(JSON.stringify(x)).toString('base64url');const signing=encode({alg:'HS256',typ:'JWT',kid})+'.'+encode(claims);
 const token=signing+'.'+crypto.createHmac('sha256',key).update(signing).digest('base64url');adminToken=token;
 await page.route('**/api/auth/login',route=>route.fulfill({status:200,contentType:'application/json',body:JSON.stringify({access_token:token,token_type:'bearer',username:account.sub,role:account.role,expires_in:900})}));
 await login(false,{username:account.sub,password:'fixture-jwt-session-only'});
 await card.getByText('Pemulihan selesai',{exact:true}).waitFor({timeout:30000});
 check('completed_restore_visible_after_relogin',true);await card.screenshot({path:root+'/restore-completed.png'});
 const cfg=await jsonRequest('/config');check('restored_encrypted_configuration_readable',cfg.status===200);
 check('telegram_remains_disabled',cfg.body.settings.telegram_alerts_enabled===false);
 check('approved_network_policy_preserved',JSON.stringify(cfg.body.settings.network_policy)===JSON.stringify(approvedPolicy));
 let fresh=0;
 for(let i=0;i<90;i++){fresh=Number(sql('SELECT count(*) FROM check_history WHERE result_json IS NOT NULL',database));if(fresh>0)break;await sleep(1000);}
 check('real_scheduler_appends_new_observations',fresh>0);result.new_observations=fresh;
 const hashAfter=sql("SELECT coalesce(sum(hashtextextended(to_jsonb(h)::text,0)::numeric),0) FROM check_history h WHERE result_json IS NULL",database);
 check('all_imported_history_unchanged_after_monitoring',hashAfter===historyHash);
 check('imported_history_count_preserved',sql('SELECT count(*) FROM check_history WHERE result_json IS NULL',database)==='1563984');
 const newest=JSON.parse(sql("SELECT json_build_object('domain',domain,'job_id',job_id) FROM check_history WHERE result_json IS NOT NULL ORDER BY checked_at DESC LIMIT 1",database));
 const history=await jsonRequest('/history?domain='+encodeURIComponent(newest.domain)+'&limit=3');check('history_api_includes_new_data',history.status===200);
 const freshJob=JSON.parse(sql("SELECT json_build_object('status',status,'source_kind',source_kind) FROM jobs WHERE job_id='"+newest.job_id+"'",database));
 check('new_observation_from_completed_scheduled_job',freshJob.status==='completed'&&freshJob.source_kind==='scheduled');
 const sla=await jsonRequest('/sla/'+encodeURIComponent(newest.domain)+'?year=2026&month=12');check('sla_after_activation',sla.status===200);
 const pdf=await fetch(base+'/api/report/pdf?limit=10',{headers:{Authorization:'Bearer '+token}});const pdfData=Buffer.from(await pdf.arrayBuffer());check('pdf_after_activation',pdf.status===200&&pdfData.subarray(0,5).toString()==='%PDF-');
 result.post_restore_auth='Initial real password login; post-restore admin JWT issued from local fixture key, no NetWatch password reset or knowledge. Only login response replaced for browser session; real restore, activation, auth/me and data APIs exercised.';
 result.status='PASS_UI_NETWATCH_RESTORE';step('UI restore, real scheduler continuity, history, SLA and PDF PASS');
 }catch(error){result.status='FAIL';result.error=error.message;console.error(error.message);if(page)try{await page.screenshot({path:root+'/failure.png',fullPage:true})}catch{};process.exitCode=1;}
 finally{result.elapsed_seconds=Math.round((Date.now()-started)/1000);fs.writeFileSync(root+'/browser-result.json',JSON.stringify(result,null,2));if(browser)await browser.close();}
})();
