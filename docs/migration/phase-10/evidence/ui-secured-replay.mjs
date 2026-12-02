import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {chromium} from '/Users/yodhi/.codex/plugins/cache/rea/rea/6.10.1/node_modules/playwright-core/index.mjs';
const out=path.dirname(fileURLToPath(import.meta.url));
const state=JSON.parse(fs.readFileSync('/private/tmp/appmon-phase10-state.json'));
const replay=JSON.parse(fs.readFileSync('/private/tmp/appmon-phase10-normal-ui-replay.json'));
assert.equal(replay.results.length,50);assert.ok(replay.results.every(r=>r.ssl.valid===true&&r.ssl.days_remaining>30));
const browser=await chromium.launch({headless:true,executablePath:'/Users/yodhi/Library/Caches/ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-mac-arm64/chrome-headless-shell'});
const context=await browser.newContext({viewport:{width:1440,height:1000}});const page=await context.newPage();let result;
try{
 await context.route('https://fonts.googleapis.com/**',r=>r.fulfill({status:200,contentType:'text/css',body:''}));
 await context.route('**/api/monitor/results/summary',r=>r.fulfill({status:200,contentType:'application/json',body:JSON.stringify({total:replay.results.length,results:replay.results})}));
 await page.goto(state.url);await page.getByRole('button',{name:'Use light theme',exact:true}).click();
 await page.getByLabel('Username',{exact:true}).fill(state.admin_username);await page.getByLabel('Password',{exact:true}).fill(state.admin_password);await page.getByRole('button',{name:'Sign In',exact:true}).click();await page.getByText('Secured',{exact:true}).waitFor();
 const badge=page.getByText('Secured',{exact:true});
 await page.getByText('100.00%',{exact:true}).waitFor();
 const sample=replay.results[0];const expectedLatency=sample.http.latency_ms.toFixed(1);const latency=page.getByRole('group',{name:sample.domain,exact:true}).locator('span').filter({hasText:new RegExp(`^${expectedLatency.replace('.','\\.')}ms$`)});await latency.waitFor();
 const colors=await badge.evaluate(e=>({text:getComputedStyle(e).color,background:getComputedStyle(e).backgroundColor,cardBackground:getComputedStyle(e.closest('.nw-card')).backgroundColor}));
 const rgb=value=>value.match(/[\d.]+/g).map(Number);const fg=rgb(colors.text),bg=rgb(colors.background),card=rgb(colors.cardBackground);const alpha=bg[3]??1;const paint=bg.slice(0,3).map((v,i)=>v*alpha+card[i]*(1-alpha));const luminance=values=>values.slice(0,3).map(v=>v/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4).reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0);const values=[luminance(fg),luminance(paint)].sort((a,b)=>b-a);const ratio=(values[0]+.05)/(values[1]+.05);
 await page.addScriptTag({path:'/private/tmp/appmon-phase6-a11y/node_modules/axe-core/axe.min.js'});
 const audit=await page.evaluate(()=>axe.run(document,{runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21aa']}}));
 await page.screenshot({path:path.join(out,'ui-secured-replay-light.png'),fullPage:true});
 result={status:audit.violations.length||ratio<4.5?'FAIL_UI_COLOR':'PASS_UI_SECURED_REPLAY',source:'Actual50normal-windowpersistedpilotresults replayed only as browser response for this component branch; notliveAPIparity',normal_window:replay.normal_window,records:50,secured_badge_visible:true,computed_colors:colors,secured_contrast_ratio:Math.round(ratio*1000)/1000,secured_normal_text_pass:ratio>=4.5,gauge_percentage_text:'100.00%',latency_sample:{domain:sample.domain,raw:sample.http.latency_ms,display:expectedLatency+'ms'},violations:audit.violations.map(v=>({id:v.id,nodes:v.nodes.map(n=>({target:n.target,summary:n.failureSummary}))})),incomplete:audit.incomplete.map(v=>({id:v.id})),backend_mutated:false,production_accessed:false};
 fs.writeFileSync(path.join(out,'ui-secured-replay-results.json'),JSON.stringify(result,null,2)+'\n');assert.equal(result.status,'PASS_UI_SECURED_REPLAY');
}finally{await browser.close();}
