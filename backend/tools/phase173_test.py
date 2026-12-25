#!/usr/bin/env python3
"""hede_ERP Day 172 验证：字典类型与字典数据真实 CRUD、唯一校验、类型改名级联、导出/选项/缓存刷新与删除保护。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
DT1="p173_status"; DT2="p173_other"; DT1N="p173_status2"
def psql(sql):
    b="/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    return subprocess.run([b,DB,"-At","-q","-c",sql],capture_output=True,text=True,timeout=30).stdout.strip()
def call(path,method="GET",body=None,token=None):
    h={"Content-Type":"application/json"}
    if token: h["Authorization"]="Bearer "+token
    req=urllib.request.Request(BASE+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
    try:
        with urllib.request.urlopen(req,timeout=30) as r: return r.status,json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        try: return e.code,json.loads(e.read().decode())
        except Exception: return e.code,{}
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:1600])
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase173"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql(f"DELETE FROM sys_dict_data WHERE dict_type LIKE 'p173_%';")
    psql(f"DELETE FROM sys_dict_type WHERE dict_type LIKE 'p173_%';")
admin=login("admin"); cleanup()
try:
    st,r=call("/api/v1/system/dict/type","POST",{"dictName":"","dictType":DT1},admin); check("type create missing name 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/type","POST",{"dictName":"P173状态","dictType":"bad type!"},admin); check("type create invalid type 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/type","POST",{"dictName":"P173状态","dictType":DT1,"remark":"r1"},admin); T1=(r.get("data") or {}).get("dictId")
    check("type create row",st==200 and isinstance(T1,int) and psql(f"SELECT dict_name||'|'||dict_type||'|'||COALESCE(remark,'') FROM sys_dict_type WHERE dict_id={T1}")=="P173状态|p173_status|r1",(st,r))
    st,r=call("/api/v1/system/dict/type","POST",{"dictName":"P173重复","dictType":DT1},admin); check("type create duplicate 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/type","POST",{"dictName":"P173其他","dictType":DT2},admin); T2=(r.get("data") or {}).get("dictId")
    st,r=call(f"/api/v1/system/dict/type/{T1}",token=admin); d=r.get("data") or {}
    check("type detail",st==200 and d.get("dictType")==DT1 and d.get("dictName")=="P173状态" and d.get("remark")=="r1",r)
    st,r=call("/api/v1/system/dict/type/999999999",token=admin); check("type detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/dict/type/list?dictType=p173&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("type list filter paginated",st==200 and d.get("total")==2 and {x.get("dictId") for x in d["items"]}=={T1,T2},r)
    st,r=call("/api/v1/system/dict/type/list?dictName=P173%E7%8A%B6%E6%80%81",token=admin); d=r.get("data") or {}
    check("type list name filter",st==200 and d.get("total")==1 and d["items"][0].get("dictId")==T1,r)
    st,r=call("/api/v1/system/dict/type/optionselect",token=admin); arr=r.get("data") or []
    check("type optionselect",st==200 and any(x.get("dictType")==DT1 and x.get("dictId")==T1 for x in arr),r)
    st,r=call("/api/v1/system/dict/type/export?dictType=p173","POST",{},admin); d=r.get("data") or {}
    check("type export rows",st==200 and d.get("total")==2 and any(x.get("dictId")==T1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/dict/type","PUT",{"dictId":999999999,"dictName":"x"},admin); check("type update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/dict/type","PUT",{"dictId":T1,"dictType":DT2},admin); check("type update duplicate type 400",st==400,(st,r))
    # data before rename
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1,"dictLabel":"","dictValue":"a"},admin); check("data create missing label 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1,"dictLabel":"标签A","dictValue":""},admin); check("data create missing value 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":"p173_none","dictLabel":"标签A","dictValue":"a"},admin); check("data create unknown type 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1,"dictLabel":"标签A","dictValue":"a","isDefault":"X"},admin); check("data create invalid isDefault 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1,"dictLabel":"标签A","dictValue":"a","dictSort":2,"isDefault":"Y","cssClass":"c1","listClass":"l1","remark":"d1"},admin); C1=(r.get("data") or {}).get("dictCode")
    row=psql(f"SELECT dict_type||'|'||dict_label||'|'||dict_value||'|'||dict_sort||'|'||is_default||'|'||css_class||'|'||list_class||'|'||remark FROM sys_dict_data WHERE dict_code={C1}") if C1 else ""
    check("data create row",st==200 and isinstance(C1,int) and row==f"{DT1}|标签A|a|2|Y|c1|l1|d1",(st,r,row))
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1,"dictLabel":"重复值","dictValue":"a"},admin); check("data create duplicate value 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/type","PUT",{"dictId":T1,"dictName":"P173状态改","dictType":DT1N,"remark":"r2"},admin)
    trow=psql(f"SELECT dict_name||'|'||dict_type||'|'||remark FROM sys_dict_type WHERE dict_id={T1}"); drow=psql(f"SELECT dict_type FROM sys_dict_data WHERE dict_code={C1}")
    check("type update cascades data dict_type",st==200 and r.get("data") is None and trow==f"P173状态改|{DT1N}|r2" and drow==DT1N,(st,r,trow,drow))
    st,r=call(f"/api/v1/system/dict/data/type/{DT1}",token=admin); arr=r.get("data") or []
    check("data by old type empty after rename",st==200 and arr==[],r)
    st,r=call(f"/api/v1/system/dict/data/type/{DT1N}",token=admin); arr=r.get("data") or []
    check("data by type returns renamed data",st==200 and [x.get("dictCode") for x in arr]==[C1],r)
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1N,"dictLabel":"标签B","dictValue":"b","dictSort":1},admin); C2=(r.get("data") or {}).get("dictCode")
    st,r=call("/api/v1/system/dict/data","POST",{"dictType":DT1N,"dictLabel":"标签C","dictValue":"c","dictSort":3},admin); C3=(r.get("data") or {}).get("dictCode")
    st,r=call(f"/api/v1/system/dict/data/type/{DT1N}",token=admin); arr=r.get("data") or []
    check("data by type sorted by dictSort",st==200 and [x.get("dictCode") for x in arr]==[C2,C1,C3],r)
    st,r=call(f"/api/v1/system/dict/data/list?dictType={DT1N}&dictLabel=%E6%A0%87%E7%AD%BEA",token=admin); d=r.get("data") or {}
    check("data list filters",st==200 and d.get("total")==1 and d["items"][0].get("dictCode")==C1,r)
    st,r=call(f"/api/v1/system/dict/data/{C1}",token=admin); d=r.get("data") or {}
    check("data detail camel",st==200 and d.get("dictValue")=="a" and d.get("dictLabel")=="标签A" and d.get("isDefault")=="Y" and d.get("dictType")==DT1N,r)
    st,r=call("/api/v1/system/dict/data/999999999",token=admin); check("data detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/dict/data","PUT",{"dictCode":C1,"dictLabel":"标签A改","dictSort":9,"isDefault":"N","cssClass":"c2","listClass":"l2","remark":"d1x"},admin)
    row=psql(f"SELECT dict_label||'|'||dict_sort||'|'||is_default||'|'||css_class||'|'||list_class||'|'||remark||'|'||dict_value FROM sys_dict_data WHERE dict_code={C1}")
    check("data update fields",st==200 and r.get("data") is None and row=="标签A改|9|N|c2|l2|d1x|a",(st,r,row))
    st,r=call("/api/v1/system/dict/data","PUT",{"dictCode":C3,"dictValue":"a"},admin); check("data update duplicate value 400",st==400,(st,r))
    st,r=call("/api/v1/system/dict/data","PUT",{"dictCode":C1,"dictValue":"a"},admin); check("data update same own value ok",st==200,(st,r))
    st,r=call("/api/v1/system/dict/data","PUT",{"dictCode":999999999,"dictLabel":"x"},admin); check("data update missing 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/dict/data/export?dictType={DT1N}","POST",{},admin); d=r.get("data") or {}
    check("data export rows",st==200 and d.get("total")==3 and any(x.get("dictCode")==C1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/dict/type/refreshCache","DELETE",token=admin); check("type refreshCache",st==200 and (r.get("data") or {}).get("refreshed") is True,(st,r))
    st,r=call(f"/api/v1/system/dict/type/{T1}","DELETE",token=admin); check("type delete with data 400",st==400 and "字典数据" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/dict/data/{C3}","DELETE",token=admin); check("data delete single",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT COUNT(*) FROM sys_dict_data WHERE dict_code={C3}")=="0",(st,r))
    st,r=call(f"/api/v1/system/dict/data/{C1},{C2}","DELETE",token=admin); d=r.get("data") or {}
    check("data delete batch",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_dict_data WHERE dict_code IN ({C1},{C2})")=="0",(st,r))
    st,r=call(f"/api/v1/system/dict/type/{T1},{T2}","DELETE",token=admin); d=r.get("data") or {}
    check("type delete batch after data cleared",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_dict_type WHERE dict_id IN ({T1},{T2})")=="0",(st,r))
    st,r=call(f"/api/v1/system/dict/type/{T1}",token=admin); check("deleted type detail 404",st==404,(st,r))
finally:
    cleanup()
print(f"PHASE173 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
