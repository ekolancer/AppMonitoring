import test from 'node:test';
import assert from 'node:assert/strict';
import { api } from './api.js';
test('SLA loads all 60 domains through bounded pages', async () => {
  const calls=[];
  globalThis.fetch=async url=>{
    calls.push(url); const offset=Number(new URL(url,'http://local').searchParams.get('offset')||0);
    const domains=Array.from({length:Math.min(50,60-offset)},(_,i)=>({domain:`d${i+offset}.example`}));
    return new Response(JSON.stringify({period:'2026-12',domains,total:60,offset,limit:50,next_offset:offset===0?50:null}),{headers:{'content-type':'application/json'}});
  };
  const data=await api.getAllSLA(2026,12);
  assert.equal(data.domains.length,60);
  assert.equal(new Set(data.domains.map(d=>d.domain)).size,60);
  assert.equal(calls.length,2);
});
