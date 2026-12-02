"""Stable legacy JSON fields, with explicitly approved migration semantics."""
from pathlib import Path
import json
OUT=Path(__file__).parent
SPEC=json.loads((OUT/'contract-field-spec.json').read_text())
ARRAYS=[]
def validate(schema,value,path='$'):
    if 'anyOf' in schema:
        errors=[]
        for option in schema['anyOf']:
            try:validate(option,value,path);return
            except AssertionError as error:errors.append(str(error))
        raise AssertionError(path+': no declared nullable/type branch matched '+str(errors))
    typ=schema.get('type')
    if typ=='object':
        assert isinstance(value,dict),path+': expected object'
        for key,child in schema.get('properties',{}).items():
            assert key in value,path+': missing '+key
            validate(child,value[key],path+'.'+key)
    elif typ=='array':
        assert isinstance(value,list),path+': expected array'
        ARRAYS.append({'path':path,'items':len(value)})
        for index,item in enumerate(value):validate(schema.get('items',{}),item,path+'['+str(index)+']')
    elif typ=='string':assert isinstance(value,str),path+': expected string'
    elif typ=='integer':assert isinstance(value,int) and not isinstance(value,bool),path+': expected integer'
    elif typ=='number':assert isinstance(value,(int,float)) and not isinstance(value,bool),path+': expected number'
    elif typ=='boolean':assert isinstance(value,bool),path+': expected boolean'
    elif typ=='null':assert value is None,path+': expected null'
def operation(n,value,status):
    ARRAYS.clear()
    row=SPEC['operations'][f'API-{n:03}']
    if status in (200,201):validate(row['preserved_schema'],value)
    return {'disposition':row['disposition'],'arrays_validated':list(ARRAYS)}
