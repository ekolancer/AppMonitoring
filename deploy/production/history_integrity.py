"""Bounded comparison of each restored legacy history value, including timezone mapping."""
import datetime,json
from itertools import zip_longest
from zoneinfo import ZoneInfo

def compare_history(snapshot,target_file,schema_file):
 spec=next(t for t in json.loads(schema_file.read_text()) if t['name']=='check_history')
 zones=json.loads((snapshot/'metadata.json').read_text())['naive_timezones']
 def normalize(row):
  for c in spec['columns']:
   if c['kind']=='TIMESTAMPTZ' and row[c['name']] is not None:
    dt=datetime.datetime.fromisoformat(row[c['name']].replace('Z','+00:00'))
    if dt.tzinfo is None:dt=dt.replace(tzinfo=ZoneInfo(zones['check_history.'+c['name']]))
    row[c['name']]=dt.astimezone(datetime.timezone.utc).isoformat()
  return row
 count=0
 with (snapshot/'history.ndjson').open() as src,target_file.open() as dst:
  for x,y in zip_longest(src,dst):
   if x is None or y is None:raise RuntimeError('History row count mismatch')
   if normalize(json.loads(x))!=normalize(json.loads(y)):raise RuntimeError('History content mismatch; data withheld')
   count+=1
 if count!=json.loads((snapshot/'manifest.json').read_text())['history_rows']:raise RuntimeError('History manifest count mismatch')
 return count
