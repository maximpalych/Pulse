-- Only project explicitly supported telemetry fields. Never expose the source
-- document, controller details, free-form log messages or raw HTTP headers.
local json = require("luci.jsonc")
local M = {}

local function uint(v, max)
  if type(v)=="string" and v:match("^%d+$") then v=tonumber(v) end
  if type(v)=="number" and v>=0 and v<=(max or 9007199254740991) and v%1==0 then return v end
  return nil
end

local function stamp(v)
  v=uint(v, 253402300799)
  if v and v>0 then return v end
  return nil
end

local function read(path, limit)
  if type(path)~="string" or #path>512 or path:find("%c")
    or not (path:match("^/") or path:match("^%a:[/\\]")) then return nil end
  local f=io.open(path,"rb")
  if not f then return nil end
  local s=f:read(limit+1)
  f:close()
  if not s or #s>limit then return nil end
  if s:match("^%s*[%[{]") then
    local ok,doc=pcall(json.parse,s)
    if ok and type(doc)=="table" then return doc end
    return nil
  end
  if #s>4096 then return nil end
  return s:match("^%s*(.-)%s*$")
end

local function subscription(data)
  if type(data)=="string" then
    local line=data:lower()
    local info=line:match("^subscription%-userinfo:%s*([^\r\n]+)$") or line
    data={}
    for part in info:gmatch("[^;]+") do
      local k,v=part:match("^%s*(%a+)%s*=%s*(%d+)%s*$")
      if k=="upload" or k=="download" or k=="total" or k=="expire" then data[k]=v end
    end
  end
  if type(data)~="table" then return nil end
  local sub={checked=stamp(data.checked), updated=stamp(data.updated), expire=stamp(data.expire),
             upload=uint(data.upload), download=uint(data.download), total=uint(data.total)}
  if data.status=="ok" or data.status=="error" then sub.status=data.status end
  if data.result=="applied" or data.result=="unchanged" then sub.result=data.result end
  if next(sub) then return sub end
  return nil
end

local scopes={
  route={"vpn","VPN"}, mihomo={"vpn","Mihomo"}, wan={"system","WAN"},
  subscription={"system","Подписка"}, backup={"system","Резервная копия"},
  router={"system","Роутер"}, failopen={"system","Защита маршрута"}
}
local phases={up="восстановлено",down="сбой",switch="смена сервера",ok="успешно"}
local function events(data,now)
  if type(data)~="table" then return nil end
  local rows={}
  for i=1,math.min(#data,512) do
    local e=data[i]
    if type(e)=="table" then
      local scope=scopes[e.scope]
      local phase=phases[e.phase]
      local t=stamp(e.time)
      if scope and phase and t and t<=now then
        rows[#rows+1]={time=t,kind=scope[1],scope=e.scope,phase=e.phase,text=scope[2].." · "..phase}
      end
    end
  end
  table.sort(rows,function(a,b) return a.time>b.time end)
  for i=#rows,101,-1 do rows[i]=nil end
  if #rows>0 then return rows end
  return nil
end

local function history(v)
  if type(v)=="string" and v:match("^[01]+$") then return v:sub(-20) end
  if type(v)~="table" then return nil end
  local h=""
  for i=math.max(1,#v-19),#v do
    local sample=v[i]
    local ms=type(sample)=="table" and uint(sample.delay,65535)
    if ms then h=h..(ms>0 and "1" or "0") end
  end
  if #h>0 then return h end
  return nil
end

local opaque_id=string.rep("[%w_-]",32)
local function stability(doc,proxy)
  if type(doc)~="table" then return nil end
  local nodes=doc[proxy and "proxies" or "nodes"]
  if type(nodes)~="table" then return nil end
  local out,n={},0
  for name,row in pairs(nodes) do
    if n>=256 then break end
    if type(name)=="string" and #name>0 and #name<=160 and not name:find("[%c:/@?=#\\]")
       and not name:find(opaque_id)
       and type(row)=="table" and not row.all then
      local h=history(row.history)
      if h then
        local _,ok=h:gsub("1","")
        local item={history=h,pct=math.floor(ok*100/#h+0.5),streak=#h:match("1*$")}
        if not proxy then
          item["until"]=stamp(row["until"])
          if row.reason=="cooldown" then item.reason="Временная пауза"
          elseif row.reason=="eligible" then item.reason="Допущен к выбору" end
        end
        out[name]=item
        n=n+1
      end
    end
  end
  if n>0 then return {nodes=out} end
  return nil
end

local modes={normal=true,waiting=true,direct=true,recovering=true,error=true}
function M.collect(config, now)
  if type(config)~="table" then return {} end
  now=stamp(now) or os.time()
  local cache={}
  local function source(k)
    local path=config[k.."_file"]
    if type(path)~="string" then return nil end
    if cache[path]==nil then cache[path]=read(path,k=="proxies" and 1048576 or 262144) or false end
    local v=cache[path]
    if k~="proxies" and type(v)=="table" and v[k]~=nil then return v[k] end
    return v
  end
  local m=source("failopen")
  local v={backup=stamp(source("backup")),pc_backup=stamp(source("pc_backup")),
           subscription=subscription(source("subscription")),events=events(source("events"),now)}
  if modes[m] then v.failopen=m end
  v.stability=stability(source("stability"),false) or stability(source("proxies"),true)
  return v
end
return M
